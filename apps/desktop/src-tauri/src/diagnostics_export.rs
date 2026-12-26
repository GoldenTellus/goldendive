//! Local-only Support diagnostics file export.
//!
//! The frontend builds the same redacted summary it can copy (no keys/tokens/
//! transcripts/prompts) and this command writes it under
//! `state_dir/diagnostics/goldendive-diagnostics-<nanos>.json` with 0600
//! permissions. Nothing is uploaded; symlinked/non-directory targets fail
//! closed and input is bounded to 64 KiB of valid JSON.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use gd_platform::StatePaths;
use serde::{Deserialize, Serialize};

pub const MAX_SUMMARY_BYTES: usize = 64 * 1024;
pub const DIAGNOSTICS_DIR: &str = "diagnostics";
pub const DIAGNOSTICS_EXPORT_NOTE: &str =
    "Local-only redacted diagnostics file; no keys, tokens, transcripts or prompts. Never uploaded.";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsExportView {
    pub path: String,
    pub bytes: u64,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsExportError {
    pub status: u16,
    pub code: String,
    pub message: String,
}

impl DiagnosticsExportError {
    fn new(status: u16, code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            status,
            code: code.into(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagnosticsExportInput {
    pub summary: String,
}

pub struct DiagnosticsExportService {
    dir: Option<PathBuf>,
}

impl DiagnosticsExportService {
    pub fn from_environment() -> Self {
        let dir = StatePaths::current().map(|paths| paths.state_dir.join(DIAGNOSTICS_DIR));
        Self { dir }
    }

    pub fn with_dir(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: Some(dir.into()),
        }
    }

    pub fn unavailable() -> Self {
        Self { dir: None }
    }

    fn dir(&self) -> Result<&PathBuf, DiagnosticsExportError> {
        self.dir.as_ref().ok_or_else(|| {
            DiagnosticsExportError::new(
                503,
                "diagnostics_export_unavailable",
                "cannot resolve the per-user state directory (HOME is not set)",
            )
        })
    }

    pub fn export(
        &self,
        input: DiagnosticsExportInput,
    ) -> Result<DiagnosticsExportView, DiagnosticsExportError> {
        if input.summary.len() > MAX_SUMMARY_BYTES {
            return Err(DiagnosticsExportError::new(
                413,
                "summary_too_large",
                format!("diagnostics summary exceeds {MAX_SUMMARY_BYTES} bytes"),
            ));
        }
        let summary = input.summary.trim();
        if summary.is_empty() {
            return Err(DiagnosticsExportError::new(
                400,
                "invalid_args",
                "diagnostics summary must not be empty",
            ));
        }
        let value: serde_json::Value = serde_json::from_str(summary).map_err(|_| {
            DiagnosticsExportError::new(
                400,
                "invalid_args",
                "diagnostics summary must be valid JSON",
            )
        })?;
        if !value.is_object() {
            return Err(DiagnosticsExportError::new(
                400,
                "invalid_args",
                "diagnostics summary must be a JSON object",
            ));
        }
        let dir = self.dir()?;
        ensure_safe_dir(dir)?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let path = dir.join(format!(
            "goldendive-diagnostics-{}-{nanos}.json",
            std::process::id()
        ));
        let document = format!("{summary}\n");
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&path).map_err(|error| {
            DiagnosticsExportError::new(
                500,
                "diagnostics_io_failed",
                format!("create diagnostics file: {error}"),
            )
        })?;
        file.write_all(document.as_bytes())
            .and_then(|_| file.sync_all())
            .map_err(|error| {
                let _ = fs::remove_file(&path);
                DiagnosticsExportError::new(
                    500,
                    "diagnostics_io_failed",
                    format!("write diagnostics file: {error}"),
                )
            })?;
        Ok(DiagnosticsExportView {
            path: path.display().to_string(),
            bytes: document.len() as u64,
            note: DIAGNOSTICS_EXPORT_NOTE.to_string(),
        })
    }
}

fn ensure_safe_dir(dir: &std::path::Path) -> Result<(), DiagnosticsExportError> {
    match fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(DiagnosticsExportError::new(
                    400,
                    "insecure_diagnostics_dir",
                    "diagnostics directory must be a real directory (symlinks are not followed)",
                ));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(dir).map_err(|error| {
                DiagnosticsExportError::new(
                    500,
                    "diagnostics_io_failed",
                    format!("create diagnostics directory: {error}"),
                )
            })?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
            }
        }
        Err(error) => {
            return Err(DiagnosticsExportError::new(
                500,
                "diagnostics_io_failed",
                format!("diagnostics directory unreadable: {error}"),
            ));
        }
    }
    Ok(())
}

/// Tauri command: write a bounded redacted diagnostics summary to the local
/// state diagnostics directory (0600, local only, never uploaded).
#[tauri::command]
pub fn diagnostics_export(
    service: tauri::State<'_, std::sync::Arc<DiagnosticsExportService>>,
    summary: String,
) -> Result<DiagnosticsExportView, DiagnosticsExportError> {
    service.export(DiagnosticsExportInput { summary })
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let id = NEXT.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!(
                "gd-diagnostics-export-{}-{label}-{id}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            Self(path)
        }

        fn dir(&self) -> PathBuf {
            self.0.join("diagnostics")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn input(text: &str) -> DiagnosticsExportInput {
        DiagnosticsExportInput {
            summary: text.to_string(),
        }
    }

    #[test]
    fn exports_valid_json_summary_as_0600_local_file() {
        let temp = TempDir::new("ok");
        let service = DiagnosticsExportService::with_dir(temp.dir());
        let summary = r#"{"app":"goldendive","helper":{"state":"ok"},"note":"no secrets"}"#;
        let view = service.export(input(summary)).unwrap();
        let path = PathBuf::from(&view.path);
        assert!(path.starts_with(temp.dir()));
        assert_eq!(fs::read_to_string(&path).unwrap(), format!("{summary}\n"));
        assert_eq!(view.bytes, (summary.len() + 1) as u64);
        assert_eq!(view.note, DIAGNOSTICS_EXPORT_NOTE);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(temp.dir()).unwrap().permissions().mode() & 0o777,
            0o700
        );
        // A second export creates a distinct file and never overwrites the first.
        let second = service.export(input(summary)).unwrap();
        assert_ne!(second.path, view.path);
    }

    #[test]
    fn rejects_invalid_or_oversized_summaries_without_writing() {
        let temp = TempDir::new("invalid");
        let service = DiagnosticsExportService::with_dir(temp.dir());
        for (text, status, code) in [
            ("", 400, "invalid_args"),
            ("not json", 400, "invalid_args"),
            ("[]", 400, "invalid_args"),
            ("123", 400, "invalid_args"),
        ] {
            let error = service.export(input(text)).unwrap_err();
            assert_eq!(error.status, status);
            assert_eq!(error.code, code);
        }
        let too_large = format!("{{\"x\":\"{}\"}}", "a".repeat(MAX_SUMMARY_BYTES));
        let error = service.export(input(&too_large)).unwrap_err();
        assert_eq!(error.status, 413);
        assert_eq!(error.code, "summary_too_large");
        assert!(!temp.dir().exists());
    }

    #[test]
    fn symlink_target_and_unavailable_dir_fail_closed() {
        let temp = TempDir::new("symlink");
        let real = temp.0.join("real-diagnostics");
        fs::create_dir_all(&real).unwrap();
        std::os::unix::fs::symlink(&real, temp.dir()).unwrap();
        let service = DiagnosticsExportService::with_dir(temp.dir());
        let error = service.export(input("{\"ok\":true}")).unwrap_err();
        assert_eq!(error.status, 400);
        assert_eq!(error.code, "insecure_diagnostics_dir");
        assert!(fs::read_dir(&real).unwrap().next().is_none());

        let unavailable = DiagnosticsExportService::unavailable();
        let error = unavailable.export(input("{\"ok\":true}")).unwrap_err();
        assert_eq!(error.status, 503);
        assert_eq!(error.code, "diagnostics_export_unavailable");
    }
}
