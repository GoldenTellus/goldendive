//! Secure file helpers for token/trust stores: symlink refusal, owner-only
//! permissions, atomic replace and optimistic-concurrency re-checks.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FileError {
    Io(String),
    Symlink(String),
    NotRegular(String),
    ParentSymlink(String),
}

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(message)
            | Self::Symlink(message)
            | Self::NotRegular(message)
            | Self::ParentSymlink(message) => f.write_str(message),
        }
    }
}

fn io_error(path: &Path, action: &str, error: io::Error) -> FileError {
    FileError::Io(format!("{}: {action}: {}", path.display(), error.kind()))
}

/// Read an optional regular file. A symlink or non-regular file is refused;
/// a missing file returns `Ok(None)` (callers treat that as an empty store).
pub(crate) fn read_optional(path: &Path) -> Result<Option<String>, FileError> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(io_error(path, "stat failed", error)),
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(FileError::Symlink(format!(
                    "{}: refusing symlink",
                    path.display()
                )));
            }
            if !meta.file_type().is_file() {
                return Err(FileError::NotRegular(format!(
                    "{}: not a regular file",
                    path.display()
                )));
            }
        }
    }
    let bytes = fs::read(path).map_err(|error| io_error(path, "read failed", error))?;
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| FileError::Io(format!("{}: file is not valid UTF-8", path.display())))
}

/// Ensure the store's parent directory exists, is not a symlink and is 0700.
pub(crate) fn ensure_parent(path: &Path) -> Result<(), FileError> {
    let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) else {
        return Ok(());
    };
    match fs::symlink_metadata(parent) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(FileError::ParentSymlink(format!(
                "{}: refusing symlinked parent directory",
                parent.display()
            )));
        }
        Ok(meta) if !meta.is_dir() => {
            return Err(FileError::Io(format!(
                "{}: parent is not a directory",
                parent.display()
            )));
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(parent)
                .map_err(|error| io_error(parent, "create dir failed", error))?;
        }
        Err(error) => return Err(io_error(parent, "stat failed", error)),
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
            .map_err(|error| io_error(parent, "chmod parent failed", error))?;
    }
    Ok(())
}

/// Write `body` to a new 0600 temp file next to `path` (refusing an existing
/// symlink target) and return its path. The caller renames it via
/// [`replace_if_unchanged`].
pub(crate) fn write_temp(path: &Path, body: &str, attempt: u32) -> Result<PathBuf, FileError> {
    ensure_parent(path)?;
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(FileError::Symlink(format!(
                "{}: refusing symlink",
                path.display()
            )));
        }
        Ok(meta) if !meta.file_type().is_file() => {
            return Err(FileError::NotRegular(format!(
                "{}: not a regular file",
                path.display()
            )));
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(io_error(path, "stat failed", error)),
    }
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("store");
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = dir.join(format!(".{name}.{}.{nanos}.{attempt}", std::process::id()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file: File = options
        .open(&tmp)
        .map_err(|error| io_error(&tmp, "create temp failed", error))?;
    file.write_all(body.as_bytes())
        .and_then(|_| file.sync_all())
        .map_err(|error| io_error(&tmp, "write temp failed", error))?;
    Ok(tmp)
}

/// Atomically replace `path` with `tmp` if the current file still matches
/// `expected_raw` (optimistic concurrency). Returns `false` when it changed;
/// the temp file is removed in that case.
pub(crate) fn replace_if_unchanged(
    path: &Path,
    tmp: &Path,
    expected_raw: Option<&str>,
) -> Result<bool, FileError> {
    let current = match read_optional(path) {
        Ok(value) => value,
        Err(error) => {
            let _ = fs::remove_file(tmp);
            return Err(error);
        }
    };
    if current.as_deref() != expected_raw {
        let _ = fs::remove_file(tmp);
        return Ok(false);
    }
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            let _ = fs::remove_file(tmp);
            return Err(FileError::Symlink(format!(
                "{}: refusing symlink",
                path.display()
            )));
        }
    }
    match fs::rename(tmp, path) {
        Ok(()) => Ok(true),
        Err(error) => {
            #[cfg(windows)]
            {
                // Windows cannot always replace an existing destination in one call.
                if path.exists() && fs::remove_file(path).is_ok() {
                    if fs::rename(tmp, path).is_ok() {
                        return Ok(true);
                    }
                }
            }
            let _ = fs::remove_file(tmp);
            Err(io_error(path, "replace failed", error))
        }
    }
}
