//! Safe file preparation for the fastbrain memory database: refuse symlinks,
//! create parent directories 0700 and the database file 0600 on Unix.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::error::MemoryError;

pub(super) fn prepare(path: &Path) -> Result<(), MemoryError> {
    refuse_symlink(path)?;
    if let Some(parent) = parent_of(path) {
        refuse_symlink(parent)?;
    }
    create_parent_dirs(path)?;
    create_db_file(path)?;
    // Re-check the final file in case it was swapped in during preparation.
    refuse_symlink(path)
}

/// Best-effort tightening of the main DB and WAL/SHM sidecar permissions.
pub(super) fn tighten(path: &Path) -> Result<(), MemoryError> {
    set_file_mode(path)?;
    for suffix in ["-wal", "-shm"] {
        let mut raw = path.as_os_str().to_os_string();
        raw.push(suffix);
        let sidecar = PathBuf::from(raw);
        if sidecar.exists() {
            set_file_mode(&sidecar)?;
        }
    }
    Ok(())
}

fn parent_of(path: &Path) -> Option<&Path> {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
}

fn refuse_symlink(path: &Path) -> Result<(), MemoryError> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(MemoryError::Symlink(path.to_path_buf())),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.into()),
    }
}

fn create_parent_dirs(path: &Path) -> Result<(), MemoryError> {
    let Some(parent) = parent_of(path) else {
        return Ok(());
    };
    if parent.exists() {
        return Ok(());
    }
    let mut created = Vec::new();
    let mut current = parent;
    while !current.exists() {
        created.push(current.to_path_buf());
        match parent_of(current) {
            Some(next) => current = next,
            None => break,
        }
    }
    fs::create_dir_all(parent)?;
    set_dir_mode(&created)?;
    Ok(())
}

#[cfg(unix)]
fn set_dir_mode(dirs: &[PathBuf]) -> Result<(), MemoryError> {
    use std::os::unix::fs::PermissionsExt;
    for dir in dirs {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn set_dir_mode(_dirs: &[PathBuf]) -> Result<(), MemoryError> {
    Ok(())
}

fn create_db_file(path: &Path) -> Result<(), MemoryError> {
    let mut options = fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?;
    set_file_mode(path)
}

#[cfg(unix)]
fn set_file_mode(path: &Path) -> Result<(), MemoryError> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    Ok(())
}

#[cfg(not(unix))]
fn set_file_mode(_path: &Path) -> Result<(), MemoryError> {
    Ok(())
}
