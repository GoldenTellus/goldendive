//! Host-wide app trust store (`state_dir/trust.json`) with hot reload.
//!
//! `trust allow|revoke|list` manages canonical app identifiers the runtime may
//! control. High-risk apps are never trusted, files are mode 0600/0700 and
//! written atomically, symlinks are refused and corrupt files fail closed.
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::apps::{is_high_risk_app, validated_apps};
use super::file;
use super::store::TokenError;

pub const TRUST_FILE: &str = "trust.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustUpdate {
    pub input: Vec<String>,
    pub removed: Vec<String>,
    pub trusted: Vec<String>,
}

fn default_version() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TrustDoc {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(
        rename = "trustedApps",
        alias = "trusted_apps",
        alias = "approvedBundleIdentifiers",
        default
    )]
    trusted_apps: Vec<String>,
}

impl Default for TrustDoc {
    fn default() -> Self {
        Self {
            version: 1,
            trusted_apps: Vec::new(),
        }
    }
}

/// File-backed trust list; cheap to clone and always re-read (hot reload).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustStore {
    path: PathBuf,
}

impl TrustStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// `StatePaths.state_dir/trust.json`.
    pub fn for_state_paths(paths: &gd_platform::StatePaths) -> Self {
        Self::new(paths.state_dir.join(TRUST_FILE))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn list(&self) -> Result<Vec<String>, TokenError> {
        Ok(self.load_doc()?.trusted_apps)
    }

    /// Approve one or more apps (idempotent; high-risk apps are refused).
    pub fn allow(&self, apps: &[String]) -> Result<TrustUpdate, TokenError> {
        let add = validated_apps(apps, true)?;
        if add.is_empty() {
            return Err(TokenError::InvalidArgs(
                "at least one app is required".into(),
            ));
        }
        self.update(|doc| {
            for app in &add {
                if !doc
                    .trusted_apps
                    .iter()
                    .any(|existing| existing.eq_ignore_ascii_case(app))
                {
                    doc.trusted_apps.push(app.clone());
                }
            }
            Ok(TrustUpdate {
                input: add.clone(),
                removed: Vec::new(),
                trusted: doc.trusted_apps.clone(),
            })
        })
    }

    /// Remove app approvals (idempotent; absent apps are reported in `removed`
    /// only when they were actually present).
    pub fn revoke(&self, apps: &[String]) -> Result<TrustUpdate, TokenError> {
        let drop = validated_apps(apps, false)?;
        if drop.is_empty() {
            return Err(TokenError::InvalidArgs(
                "at least one app is required".into(),
            ));
        }
        self.update(|doc| {
            let removed: Vec<String> = drop
                .iter()
                .filter(|app| {
                    doc.trusted_apps
                        .iter()
                        .any(|existing| existing.eq_ignore_ascii_case(app))
                })
                .cloned()
                .collect();
            doc.trusted_apps
                .retain(|existing| !drop.iter().any(|app| app.eq_ignore_ascii_case(existing)));
            Ok(TrustUpdate {
                input: drop.clone(),
                removed,
                trusted: doc.trusted_apps.clone(),
            })
        })
    }

    /// Whether an app is currently trusted (case-insensitive; empty and
    /// high-risk identifiers are never trusted; read errors fail closed).
    pub fn is_trusted(&self, app: &str) -> bool {
        let key = app.trim();
        if key.is_empty() || is_high_risk_app(key) {
            return false;
        }
        self.list()
            .map(|apps| apps.iter().any(|item| item.eq_ignore_ascii_case(key)))
            .unwrap_or(false)
    }

    /// Execution-boundary allowlist hook (`gd_core::AppAllowlist`).
    pub fn allowlist(&self) -> TrustAllowlist {
        TrustAllowlist {
            store: self.clone(),
        }
    }

    fn load_doc(&self) -> Result<TrustDoc, TokenError> {
        let raw = file::read_optional(&self.path)
            .map_err(|error| TokenError::Store(error.to_string()))?;
        match raw {
            None => Ok(TrustDoc::default()),
            Some(text) => parse_doc(&text, &self.path),
        }
    }

    fn update<T>(
        &self,
        mut change: impl FnMut(&mut TrustDoc) -> Result<T, TokenError>,
    ) -> Result<T, TokenError> {
        for attempt in 0..8u32 {
            let raw = file::read_optional(&self.path)
                .map_err(|error| TokenError::Store(error.to_string()))?;
            let mut doc = match &raw {
                None => TrustDoc::default(),
                Some(text) => parse_doc(text, &self.path)?,
            };
            let value = change(&mut doc)?;
            doc.version = 1;
            let body = format!(
                "{}\n",
                serde_json::to_string_pretty(&doc)
                    .map_err(|error| { TokenError::Store(format!("serialize failed: {error}")) })?
            );
            let tmp = file::write_temp(&self.path, &body, attempt)
                .map_err(|error| TokenError::Store(error.to_string()))?;
            if file::replace_if_unchanged(&self.path, &tmp, raw.as_deref())
                .map_err(|error| TokenError::Store(error.to_string()))?
            {
                return Ok(value);
            }
        }
        Err(TokenError::Store(format!(
            "{}: trust store kept changing; update aborted",
            self.path.display()
        )))
    }
}

/// `gd_core::AppAllowlist` adapter backed by the hot-reloading trust store.
#[derive(Debug, Clone)]
pub struct TrustAllowlist {
    store: TrustStore,
}

impl gd_core::AppAllowlist for TrustAllowlist {
    fn allows(&self, app: &str) -> bool {
        self.store.is_trusted(app)
    }
}

fn parse_doc(text: &str, path: &Path) -> Result<TrustDoc, TokenError> {
    let mut doc: TrustDoc = serde_json::from_str(text).map_err(|error| {
        TokenError::Corrupt(format!("{}: invalid trust file: {error}", path.display()))
    })?;
    if doc.version != 1 {
        return Err(corrupt(
            path,
            &format!("unsupported trust version {}", doc.version),
        ));
    }
    doc.trusted_apps = validated_apps(&doc.trusted_apps, true)
        .map_err(|error| corrupt(path, &error.to_string()))?;
    Ok(doc)
}

fn corrupt(path: &Path, reason: &str) -> TokenError {
    TokenError::Corrupt(format!("{}: {reason}", path.display()))
}
