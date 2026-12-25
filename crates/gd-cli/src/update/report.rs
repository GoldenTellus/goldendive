//! JSON/text reports for update apply and rollback.
#![forbid(unsafe_code)]

use serde::Serialize;

pub const APPLY_STEPS: [&str; 6] = [
    "verify signed manifest (Ed25519) and monotonic version policy",
    "download artifact into a private 0700 staging dir with bounded retries/Range",
    "verify artifact size and SHA-256, then safely extract ustar payload",
    "verify macOS code signature/notarization for app bundles (skip+warn otherwise)",
    "run stop hooks for helper/service/bridge, back up install dir, atomically swap",
    "record update state (0600) and start helper/service/bridge hooks",
];

pub const ROLLBACK_STEPS: [&str; 4] = [
    "stop service/helper/bridge processes before touching installed files",
    "verify the recorded rollback snapshot directory",
    "move current install aside, restore the previous snapshot atomically",
    "record restored update state and start service/helper/bridge hooks",
];

#[derive(Debug, Clone, Serialize)]
pub struct ApplyReport {
    pub command: &'static str,
    pub executed: bool,
    pub dry_run: bool,
    pub requires_consent: bool,
    pub current_version: String,
    pub version: String,
    pub previous_version: Option<String>,
    pub channel: String,
    pub published_at: String,
    pub sha256: String,
    pub size: u64,
    pub signature_verified: bool,
    pub notes_present: bool,
    pub install_dir: String,
    pub update_dir: String,
    pub staging_dir: String,
    pub backup_dir: String,
    pub rollback_path: Option<String>,
    pub download_method: Option<&'static str>,
    pub download_requests: u32,
    pub code_signature: &'static str,
    pub lifecycle_hook: &'static str,
    pub warnings: Vec<String>,
    pub steps: Vec<String>,
}

impl ApplyReport {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".into())
    }

    pub fn to_text(&self) -> String {
        let mut lines = vec![
            format!(
                "update apply (executed={} dry_run={} signature_verified={} requires_consent={})",
                self.executed, self.dry_run, self.signature_verified, self.requires_consent
            ),
            format!(
                "version={} current_version={} previous_version={} channel={}",
                self.version,
                self.current_version,
                self.previous_version.as_deref().unwrap_or("none"),
                self.channel
            ),
            format!(
                "published_at={} size={} sha256={}",
                self.published_at, self.size, self.sha256
            ),
            format!("install_dir={}", self.install_dir),
            format!(
                "update_dir={} staging_dir={} backup_dir={}",
                self.update_dir, self.staging_dir, self.backup_dir
            ),
            format!(
                "rollback_path={} download_method={} download_requests={}",
                self.rollback_path.as_deref().unwrap_or("none"),
                self.download_method.unwrap_or("none"),
                self.download_requests
            ),
            format!(
                "code_signature={} lifecycle_hook={} notes_present={}",
                self.code_signature, self.lifecycle_hook, self.notes_present
            ),
        ];
        for warning in &self.warnings {
            lines.push(format!("warning: {warning}"));
        }
        for (index, step) in self.steps.iter().enumerate() {
            lines.push(format!("{}. {step}", index + 1));
        }
        lines.join("\n")
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RollbackReport {
    pub command: &'static str,
    pub executed: bool,
    pub dry_run: bool,
    pub current_version: Option<String>,
    pub restored_version: Option<String>,
    pub install_dir: Option<String>,
    pub rollback_path: Option<String>,
    pub lifecycle_hook: &'static str,
    pub warnings: Vec<String>,
    pub steps: Vec<String>,
}

impl RollbackReport {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".into())
    }

    pub fn to_text(&self) -> String {
        let mut lines = vec![
            format!(
                "update rollback (executed={} dry_run={} lifecycle_hook={})",
                self.executed, self.dry_run, self.lifecycle_hook
            ),
            format!(
                "current_version={} restored_version={}",
                self.current_version.as_deref().unwrap_or("unknown"),
                self.restored_version.as_deref().unwrap_or("unknown")
            ),
            format!(
                "install_dir={} rollback_path={}",
                self.install_dir.as_deref().unwrap_or("unknown"),
                self.rollback_path.as_deref().unwrap_or("none")
            ),
        ];
        for warning in &self.warnings {
            lines.push(format!("warning: {warning}"));
        }
        for (index, step) in self.steps.iter().enumerate() {
            lines.push(format!("{}. {step}", index + 1));
        }
        lines.join("\n")
    }
}
