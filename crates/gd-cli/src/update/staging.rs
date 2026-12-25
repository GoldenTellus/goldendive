//! Private staging directories, file permissions, path safety and update state.
#![forbid(unsafe_code)]

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::CliError;

pub const STATE_FILE: &str = "state.json";
const MAX_STATE_BYTES: usize = 64 * 1024;
static NONCE: AtomicU64 = AtomicU64::new(1);

/// Monotonic-enough unique identifier for staging dirs and backup names.
pub fn unique_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let count = NONCE.fetch_add(1, Ordering::SeqCst);
    format!("{}-{nanos}-{count}", std::process::id())
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Create (if needed) and lock down a directory to 0700, rejecting symlinks.
pub fn ensure_private_dir(path: &Path) -> Result<(), CliError> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(CliError::Io(format!(
                    "{} must be a real directory, not a symlink or file",
                    path.display()
                )));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(path)
                .map_err(|e| CliError::Io(format!("cannot create {}: {e}", path.display())))?;
        }
        Err(error) => {
            return Err(CliError::Io(format!(
                "cannot inspect {}: {error}",
                path.display()
            )))
        }
    }
    set_mode(path, 0o700)?;
    Ok(())
}

/// Create a fresh 0700 staging directory under `root`.
pub fn create_private_stage(root: &Path, prefix: &str) -> Result<PathBuf, CliError> {
    ensure_private_dir(root)?;
    for _ in 0..8 {
        let path = root.join(format!("{prefix}-{}", unique_id()));
        match create_dir_single(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(CliError::Io(format!(
                    "cannot create staging directory: {error}"
                )))
            }
        }
    }
    Err(CliError::Io(
        "cannot allocate a unique staging directory".into(),
    ))
}

pub fn create_private_file_new(path: &Path, data: &[u8]) -> Result<(), CliError> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .map_err(|e| CliError::Io(format!("cannot create staged file: {e}")))?;
    file.write_all(data)
        .map_err(|e| CliError::Io(format!("cannot write staged file: {e}")))?;
    file.sync_all()
        .map_err(|e| CliError::Io(format!("cannot sync staged file: {e}")))?;
    set_mode(path, 0o600)?;
    Ok(())
}

/// Atomically replace `path` with `data` using a private 0600 temp file.
pub fn write_private_file_atomic(path: &Path, data: &[u8]) -> Result<(), CliError> {
    let parent = path
        .parent()
        .ok_or_else(|| CliError::Io("state path has no parent directory".into()))?;
    let tmp = parent.join(format!(".tmp-{}", unique_id()));
    let result = create_private_file_new(&tmp, data).and_then(|()| {
        fs::rename(&tmp, path).map_err(|e| CliError::Io(format!("cannot replace state file: {e}")))
    });
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Read a bounded regular file without following symlinks.
pub fn read_bounded_regular_file(path: &Path, limit: usize) -> Result<Vec<u8>, CliError> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| CliError::Io(format!("cannot inspect file: {e}")))?;
    if meta.file_type().is_symlink() {
        return Err(CliError::Io("refusing to read a symlink".into()));
    }
    if !meta.is_file() {
        return Err(CliError::Io("expected a regular file".into()));
    }
    if meta.len() > limit as u64 {
        return Err(CliError::Io("file is too large".into()));
    }
    let file = File::open(path).map_err(|e| CliError::Io(format!("cannot open file: {e}")))?;
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| CliError::Io(format!("cannot read file: {e}")))?;
    if bytes.len() > limit {
        return Err(CliError::Io("file is too large".into()));
    }
    Ok(bytes)
}

/// Resolve a CLI directory argument to an absolute, traversal-free path.
pub fn safe_absolute_dir(raw: &str, label: &str) -> Result<PathBuf, CliError> {
    let invalid = || CliError::InvalidArgs(format!("{label} must be a safe directory path"));
    if raw.trim().is_empty() || raw.contains('\0') {
        return Err(invalid());
    }
    let mut path = PathBuf::from(raw.trim());
    if path.is_relative() {
        let cwd = std::env::current_dir().map_err(|_| invalid())?;
        path = cwd.join(path);
    }
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(invalid());
    }
    if path.parent().is_none() || path.file_name().is_none() {
        return Err(invalid());
    }
    Ok(path)
}

/// Reject symlink/root install targets and targets that would contain state.
pub fn validate_install_dir(install: &Path, update_dir: &Path) -> Result<(), CliError> {
    if install.parent().is_none() || install.file_name().is_none() {
        return Err(CliError::InvalidArgs(
            "--install-dir must be a non-root directory".into(),
        ));
    }
    if update_dir.starts_with(install) {
        return Err(CliError::InvalidArgs(
            "--install-dir must not contain the update state directory".into(),
        ));
    }
    match fs::symlink_metadata(install) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(CliError::InvalidArgs(
                    "--install-dir must not be a symlink".into(),
                ));
            }
            if !meta.is_dir() {
                return Err(CliError::InvalidArgs(
                    "--install-dir exists but is not a directory".into(),
                ));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(CliError::Io(format!(
                "cannot inspect --install-dir: {error}"
            )))
        }
    }
    Ok(())
}

/// Remove a staging directory we created (never follows symlinks).
pub fn remove_dir_private(path: &Path) {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.is_dir() && !meta.file_type().is_symlink() {
            let _ = fs::remove_dir_all(path);
        }
    }
}

pub fn set_mode(path: &Path, mode: u32) -> Result<(), CliError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode))
            .map_err(|e| CliError::Io(format!("cannot set permissions: {e}")))?;
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
    Ok(())
}

fn create_dir_single(path: &Path) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateState {
    pub current_version: String,
    pub previous_version: Option<String>,
    pub install_dir: String,
    pub rollback_path: Option<String>,
    pub updated_at_unix: u64,
    pub sha256: Option<String>,
}

pub fn state_path(update_dir: &Path) -> PathBuf {
    update_dir.join(STATE_FILE)
}

pub fn read_state(update_dir: &Path) -> Result<Option<UpdateState>, CliError> {
    let path = state_path(update_dir);
    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(CliError::Io("cannot inspect update state file".into())),
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(CliError::Io(
                    "update state path must be a regular file".into(),
                ));
            }
        }
    }
    let bytes = read_bounded_regular_file(&path, MAX_STATE_BYTES)
        .map_err(|_| CliError::Io("cannot read update state file".into()))?;
    let state: UpdateState = serde_json::from_slice(&bytes)
        .map_err(|_| CliError::Io("update state file is not valid JSON".into()))?;
    if !super::version::valid_version(&state.current_version) {
        return Err(CliError::Io(
            "update state has an invalid current_version".into(),
        ));
    }
    Ok(Some(state))
}

pub fn write_state(update_dir: &Path, state: &UpdateState) -> Result<(), CliError> {
    ensure_private_dir(update_dir)?;
    let mut bytes = serde_json::to_vec_pretty(state)
        .map_err(|_| CliError::Io("cannot serialize update state".into()))?;
    bytes.push(b'\n');
    write_private_file_atomic(&state_path(update_dir), &bytes)
}
