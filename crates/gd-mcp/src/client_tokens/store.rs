//! Per-client bearer token store (`state_dir/tokens.json`).
//!
//! Secrets are generated from OS randomness (`gd_tok_<64 hex>`), printed once
//! by the CLI and stored only as SHA-256 hex. Verification is constant-time and
//! always re-reads the file so CLI grants/revokes take effect immediately.
use std::path::{Path, PathBuf};

use super::apps::validated_apps;
use super::doc::{
    find_index, hash_secret, parse_doc, validate_name, TokenDoc, TokenRecord, MAX_APPS_PER_TOKEN,
    MAX_TOKENS,
};
use super::file;
use super::os;
use crate::policy::constant_time_eq;

pub use super::types::{ClientGrant, CreatedToken, PublicToken, RevokedToken, TokenError};
pub const TOKENS_FILE: &str = "tokens.json";
pub const TOKEN_SECRET_PREFIX: &str = "gd_tok_";

/// File-backed token store; cheap to clone (just the path), hot-reloading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenStore {
    path: PathBuf,
}

impl TokenStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// `StatePaths.state_dir/tokens.json`.
    pub fn for_state_paths(paths: &gd_platform::StatePaths) -> Self {
        Self::new(paths.state_dir.join(TOKENS_FILE))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Create a token with a fresh 32-byte secret; the plaintext secret is
    /// returned once and only its SHA-256 hash is persisted.
    pub fn create(&self, name: &str, apps: &[String]) -> Result<CreatedToken, TokenError> {
        let clean_name = validate_name(name)?;
        let allowed_apps = validated_apps(apps, true)?;
        if allowed_apps.len() > MAX_APPS_PER_TOKEN {
            return Err(TokenError::InvalidArgs(format!(
                "a token can allow at most {MAX_APPS_PER_TOKEN} apps"
            )));
        }
        let mut random = [0u8; 36];
        os::secure_random(&mut random)?;
        let secret = format!("{TOKEN_SECRET_PREFIX}{}", os::hex_lower(&random[..32]));
        let id = format!("tok_{}", os::hex_lower(&random[32..]));
        let record = TokenRecord {
            id,
            name: clean_name,
            hash: hash_secret(&secret),
            allowed_apps,
            created_at: os::iso8601_now(),
            revoked: false,
        };
        let public = record.public();
        self.update(|doc| {
            if doc.tokens.len() >= MAX_TOKENS {
                return Err(TokenError::Limit(format!(
                    "token limit reached ({MAX_TOKENS} tokens)"
                )));
            }
            if doc.tokens.iter().any(|existing| existing.id == record.id) {
                return Err(TokenError::Store(
                    "generated token id collided; retry".into(),
                ));
            }
            doc.tokens.push(record.clone());
            Ok(())
        })?;
        Ok(CreatedToken {
            token: secret,
            record: public,
        })
    }

    pub fn list(&self) -> Result<Vec<PublicToken>, TokenError> {
        Ok(self
            .load_doc()?
            .tokens
            .iter()
            .map(TokenRecord::public)
            .collect())
    }

    /// Add app grants to an active token by id or unique name (idempotent).
    pub fn grant(&self, id_or_name: &str, apps: &[String]) -> Result<PublicToken, TokenError> {
        let add = validated_apps(apps, true)?;
        if add.is_empty() {
            return Err(TokenError::InvalidArgs(
                "at least one app is required".into(),
            ));
        }
        self.update(|doc| {
            let index = find_index(&doc.tokens, id_or_name)?;
            let record = &mut doc.tokens[index];
            for app in &add {
                if !record
                    .allowed_apps
                    .iter()
                    .any(|existing| existing.eq_ignore_ascii_case(app))
                {
                    record.allowed_apps.push(app.clone());
                }
            }
            if record.allowed_apps.len() > MAX_APPS_PER_TOKEN {
                return Err(TokenError::InvalidArgs(format!(
                    "a token can allow at most {MAX_APPS_PER_TOKEN} apps"
                )));
            }
            Ok(record.public())
        })
    }

    /// Remove app grants from an active token by id or unique name (idempotent).
    pub fn revoke_app(&self, id_or_name: &str, apps: &[String]) -> Result<PublicToken, TokenError> {
        let drop = validated_apps(apps, false)?;
        if drop.is_empty() {
            return Err(TokenError::InvalidArgs(
                "at least one app is required".into(),
            ));
        }
        self.update(|doc| {
            let index = find_index(&doc.tokens, id_or_name)?;
            let record = &mut doc.tokens[index];
            record
                .allowed_apps
                .retain(|existing| !drop.iter().any(|app| app.eq_ignore_ascii_case(existing)));
            Ok(record.public())
        })
    }

    /// Revoke an active token by id or unique name. Repeated revokes succeed
    /// with `revoked: false` instead of failing.
    pub fn revoke(&self, id_or_name: &str) -> Result<RevokedToken, TokenError> {
        let query = id_or_name.trim();
        if query.is_empty() {
            return Err(TokenError::InvalidArgs("token id is required".into()));
        }
        self.update(|doc| match find_index(&doc.tokens, query) {
            Ok(index) => {
                let removed = doc.tokens.remove(index);
                Ok(RevokedToken {
                    revoked: true,
                    id: removed.id,
                    name: Some(removed.name),
                })
            }
            Err(TokenError::NotFound(_)) => Ok(RevokedToken {
                revoked: false,
                id: query.to_string(),
                name: None,
            }),
            Err(other) => Err(other),
        })
    }

    /// Resolve a bearer secret against active tokens. Load/parse errors are
    /// returned so callers can deny all per-client tokens (fail-closed).
    pub fn verify_secret(&self, secret: &str) -> Result<Option<ClientGrant>, TokenError> {
        if secret.is_empty() {
            return Ok(None);
        }
        let doc = self.load_doc()?;
        let candidate = hash_secret(secret);
        let mut matched: Option<&TokenRecord> = None;
        for record in &doc.tokens {
            if constant_time_eq(record.hash.as_bytes(), candidate.as_bytes()) {
                matched = Some(record);
            }
        }
        Ok(matched.map(|record| ClientGrant {
            id: record.id.clone(),
            name: record.name.clone(),
            allowed_apps: record.allowed_apps.clone(),
        }))
    }

    fn load_doc(&self) -> Result<TokenDoc, TokenError> {
        let raw = file::read_optional(&self.path)
            .map_err(|error| TokenError::Store(error.to_string()))?;
        match raw {
            None => Ok(TokenDoc::default()),
            Some(text) => parse_doc(&text, &self.path),
        }
    }

    fn update<T>(
        &self,
        mut change: impl FnMut(&mut TokenDoc) -> Result<T, TokenError>,
    ) -> Result<T, TokenError> {
        for attempt in 0..8u32 {
            let raw = file::read_optional(&self.path)
                .map_err(|error| TokenError::Store(error.to_string()))?;
            let mut doc = match &raw {
                None => TokenDoc::default(),
                Some(text) => parse_doc(text, &self.path)?,
            };
            let value = change(&mut doc)?;
            doc.version = 1;
            doc.tokens.retain(|record| !record.revoked);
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
            "{}: token store kept changing; update aborted",
            self.path.display()
        )))
    }
}
