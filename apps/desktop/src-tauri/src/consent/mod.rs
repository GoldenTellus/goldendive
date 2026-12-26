//! Backend-persisted first-use disclosure consent for desktop sessions.
//!
//! The Tauri webview keeps onboarding state for UI continuity, but the Rust
//! session service refuses to submit tasks unless this owner-only consent record
//! exists and matches the current disclosure version. Writes are atomic 0600 in
//! a 0700 state directory; symlinks and loose permissions are rejected.

pub mod commands;
mod store;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use gd_platform::StatePaths;
use serde::{Deserialize, Serialize};

use store::{
    normalize_recipients, now_ms, read_record, reject_symlink_target,
    validate_existing_private_dir, write_atomic,
};

pub use commands::{consent_record, consent_revoke, consent_status};

pub const DISCLOSURE_VERSION: u32 = 1;
pub const CONSENT_SCHEMA_VERSION: u32 = 1;
pub(super) const MAX_RECIPIENTS: usize = 32;
pub(super) const MAX_RECIPIENT_LEN: usize = 253;
pub(super) const MAX_CONSENT_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConsentRecord {
    pub schema_version: u32,
    pub acknowledged: bool,
    pub disclosure_version: u32,
    pub recipients: Vec<String>,
    pub agreed_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConsentStatusView {
    pub path: String,
    pub recorded: bool,
    pub valid: bool,
    /// ok | missing | invalid | stale_version | unavailable
    pub state: String,
    pub disclosure_version: u32,
    pub recipients: Vec<String>,
    pub agreed_at_ms: Option<u64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConsentError {
    pub status: u16,
    pub code: String,
    pub message: String,
}

impl ConsentError {
    fn new(status: u16, code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            status,
            code: code.into(),
            message: message.into(),
        }
    }

    pub(super) fn invalid(code: &str, message: impl Into<String>) -> Self {
        Self::new(400, code, message)
    }

    pub(super) fn unavailable(message: impl Into<String>) -> Self {
        Self::new(503, "consent_unavailable", message)
    }

    pub(super) fn internal(message: impl Into<String>) -> Self {
        Self::new(500, "consent_io_failed", message)
    }

    pub(super) fn invalid_for_dir(message: String) -> Self {
        Self::invalid("insecure_state_dir", message)
    }
}

pub struct ConsentService {
    path: Option<PathBuf>,
}

impl ConsentService {
    pub fn from_environment() -> Self {
        let path = StatePaths::current().map(|paths| paths.state_dir.join("consent.json"));
        Self { path }
    }

    pub fn with_path(path: impl Into<PathBuf>) -> Self {
        Self {
            path: Some(path.into()),
        }
    }

    fn path(&self) -> Result<&Path, ConsentError> {
        self.path.as_deref().ok_or_else(|| {
            ConsentError::unavailable(
                "cannot resolve the per-user state directory (HOME is not set)",
            )
        })
    }

    pub fn status(&self) -> ConsentStatusView {
        let Some(path) = self.path.as_deref() else {
            return self.unavailable_view(
                "",
                "cannot resolve the per-user state directory (HOME is not set)",
            );
        };
        let display = path.display().to_string();
        match read_record(path) {
            Ok(None) => self.missing_view(&display),
            Ok(Some(record)) => self.record_view(&display, record),
            Err(message) => self.invalid_view(&display, message),
        }
    }

    pub fn is_valid(&self) -> bool {
        self.status().valid
    }

    pub fn record(
        &self,
        recipients: Vec<String>,
        disclosure_version: u32,
    ) -> Result<ConsentStatusView, ConsentError> {
        let path = self.path()?;
        let version = disclosure_version;
        if version != DISCLOSURE_VERSION {
            return Err(ConsentError::invalid(
                "disclosure_version_mismatch",
                format!("disclosure version must be {DISCLOSURE_VERSION}"),
            ));
        }
        let recipients = normalize_recipients(&recipients)?;
        let record = ConsentRecord {
            schema_version: CONSENT_SCHEMA_VERSION,
            acknowledged: true,
            disclosure_version: version,
            recipients,
            agreed_at_ms: now_ms(),
        };
        reject_symlink_target(path)?;
        let text = serde_json::to_string_pretty(&record)
            .map_err(|error| ConsentError::internal(format!("serialize consent: {error}")))?;
        write_atomic(path, &format!("{text}\n"))?;
        let reloaded = read_record(path)
            .map_err(ConsentError::internal)?
            .ok_or_else(|| ConsentError::internal("consent file missing after write"))?;
        let view = self.record_view(&path.display().to_string(), reloaded);
        if !view.valid {
            return Err(ConsentError::internal(
                view.error
                    .unwrap_or_else(|| "recorded consent failed validation".into()),
            ));
        }
        Ok(view)
    }

    pub fn revoke(&self) -> Result<ConsentStatusView, ConsentError> {
        let path = self.path()?;
        if let Some(dir) = path.parent() {
            validate_existing_private_dir(dir).map_err(ConsentError::invalid_for_dir)?;
        }
        if let Ok(meta) = std::fs::symlink_metadata(path) {
            if !meta.file_type().is_symlink() && !meta.is_file() {
                return Err(ConsentError::internal(
                    "consent path is not a regular file or symlink",
                ));
            }
        }
        match std::fs::remove_file(path) {
            Ok(()) => Ok(self.missing_view(&path.display().to_string())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok(self.missing_view(&path.display().to_string()))
            }
            Err(error) => Err(ConsentError::internal(format!(
                "remove consent file: {error}"
            ))),
        }
    }

    fn missing_view(&self, path: &str) -> ConsentStatusView {
        ConsentStatusView {
            path: path.to_string(),
            recorded: false,
            valid: false,
            state: "missing".into(),
            disclosure_version: DISCLOSURE_VERSION,
            recipients: Vec::new(),
            agreed_at_ms: None,
            error: None,
        }
    }

    fn invalid_view(&self, path: &str, error: impl Into<String>) -> ConsentStatusView {
        ConsentStatusView {
            path: path.to_string(),
            recorded: true,
            valid: false,
            state: "invalid".into(),
            disclosure_version: DISCLOSURE_VERSION,
            recipients: Vec::new(),
            agreed_at_ms: None,
            error: Some(error.into()),
        }
    }

    fn unavailable_view(&self, path: &str, error: impl Into<String>) -> ConsentStatusView {
        ConsentStatusView {
            path: path.to_string(),
            recorded: false,
            valid: false,
            state: "unavailable".into(),
            disclosure_version: DISCLOSURE_VERSION,
            recipients: Vec::new(),
            agreed_at_ms: None,
            error: Some(error.into()),
        }
    }

    fn record_view(&self, path: &str, record: ConsentRecord) -> ConsentStatusView {
        let stale = record.disclosure_version != DISCLOSURE_VERSION;
        ConsentStatusView {
            path: path.to_string(),
            recorded: true,
            valid: !stale,
            state: if stale { "stale_version" } else { "ok" }.into(),
            disclosure_version: record.disclosure_version,
            recipients: record.recipients,
            agreed_at_ms: Some(record.agreed_at_ms),
            error: if stale {
                Some(format!(
                    "consent disclosure version {} is stale (current {DISCLOSURE_VERSION})",
                    record.disclosure_version
                ))
            } else {
                None
            },
        }
    }
}
