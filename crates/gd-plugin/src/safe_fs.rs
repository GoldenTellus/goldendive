//! Bounded, symlink-rejecting filesystem access rooted at a designated project directory.
//!
//! Vertical plugin executors never touch arbitrary paths: every relative path is
//! validated component-by-component, symlinks are rejected, reads/writes are
//! size-bounded and writes are atomic (temp file + rename in the same directory).
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::manifest::PluginError;

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn invalid(message: impl Into<String>) -> PluginError {
    PluginError::Invalid(message.into())
}

/// Validate a relative path string: no absolute paths, no `.`/`..`, no NUL,
/// no empty components and bounded length.
pub fn validate_relative_path(rel: &str) -> Result<PathBuf, PluginError> {
    if rel.trim().is_empty() {
        return Err(invalid("invalid_args: path is required"));
    }
    if rel.len() > 1024 {
        return Err(invalid("invalid_args: path is too long"));
    }
    if rel.contains('\0') {
        return Err(invalid("invalid_args: path contains NUL"));
    }
    let path = Path::new(rel);
    if path.is_absolute() {
        return Err(invalid(
            "invalid_args: path must be relative to project dir",
        ));
    }
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                if part.is_empty() || part.to_str().is_none() {
                    return Err(invalid("invalid_args: path component is invalid"));
                }
                out.push(part);
            }
            Component::CurDir => {
                return Err(invalid("invalid_args: '.' path component is not allowed"));
            }
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(invalid(
                    "invalid_args: path traversal and absolute paths are not allowed",
                ));
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err(invalid("invalid_args: path is required"));
    }
    Ok(out)
}

/// A canonical project root with safe relative-path operations.
#[derive(Debug, Clone)]
pub struct SafeRoot {
    root: PathBuf,
}

impl SafeRoot {
    /// Bind to an existing real directory (symlinked roots are rejected).
    pub fn new(root: impl AsRef<Path>) -> Result<Self, PluginError> {
        let root = root.as_ref();
        let meta = fs::symlink_metadata(root)
            .map_err(|e| invalid(format!("project dir unreadable: {e}")))?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(invalid("project dir must be a real directory"));
        }
        let canonical = fs::canonicalize(root)
            .map_err(|e| invalid(format!("project dir unresolvable: {e}")))?;
        Ok(Self { root: canonical })
    }

    pub fn path(&self) -> &Path {
        &self.root
    }

    /// Walk existing components rejecting symlinks. Returns `None` when a
    /// component (or the leaf) does not exist.
    pub fn lstat(&self, rel: &str) -> Result<Option<fs::Metadata>, PluginError> {
        let rel = validate_relative_path(rel)?;
        let mut current = self.root.clone();
        for component in rel.components() {
            let Component::Normal(part) = component else {
                return Err(invalid("invalid_args: path component is invalid"));
            };
            current.push(part);
            match fs::symlink_metadata(&current) {
                Ok(meta) => {
                    if meta.file_type().is_symlink() {
                        return Err(invalid("path contains a symlink, which is not allowed"));
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(err) => return Err(invalid(format!("path metadata failed: {err}"))),
            }
        }
        fs::symlink_metadata(&current)
            .map(Some)
            .map_err(|e| invalid(format!("path metadata failed: {e}")))
    }

    /// Resolve an existing regular file under the root.
    pub fn resolve_file(
        &self,
        rel: &str,
        max_bytes: u64,
    ) -> Result<(PathBuf, fs::Metadata), PluginError> {
        let rel = validate_relative_path(rel)?;
        let mut current = self.root.clone();
        let components: Vec<_> = rel.components().collect();
        for (index, component) in components.iter().enumerate() {
            let Component::Normal(part) = component else {
                return Err(invalid("invalid_args: path component is invalid"));
            };
            current.push(part);
            let meta = fs::symlink_metadata(&current)
                .map_err(|e| invalid(format!("path unreadable: {e}")))?;
            if meta.file_type().is_symlink() {
                return Err(invalid("path contains a symlink, which is not allowed"));
            }
            let last = index + 1 == components.len();
            if last {
                if !meta.is_file() {
                    return Err(invalid("path must be a regular file"));
                }
                if meta.len() > max_bytes {
                    return Err(invalid(format!("file exceeds {max_bytes} bytes")));
                }
            } else if !meta.is_dir() {
                return Err(invalid("path parent must be a directory"));
            }
        }
        let canonical =
            fs::canonicalize(&current).map_err(|e| invalid(format!("path unresolvable: {e}")))?;
        if !canonical.starts_with(&self.root) {
            return Err(invalid("path escapes the project dir"));
        }
        let meta = fs::symlink_metadata(&canonical)
            .map_err(|e| invalid(format!("path unreadable: {e}")))?;
        if meta.len() > max_bytes {
            return Err(invalid(format!("file exceeds {max_bytes} bytes")));
        }
        Ok((canonical, meta))
    }

    /// Metadata-only validation for an existing regular file (e.g. audio asset).
    pub fn file_metadata(
        &self,
        rel: &str,
        max_bytes: u64,
    ) -> Result<(PathBuf, fs::Metadata), PluginError> {
        self.resolve_file(rel, max_bytes)
    }

    /// Read a bounded file as bytes.
    pub fn read_bounded(&self, rel: &str, max_bytes: u64) -> Result<Vec<u8>, PluginError> {
        let (path, _) = self.resolve_file(rel, max_bytes)?;
        let file = File::open(&path).map_err(|e| invalid(format!("file open failed: {e}")))?;
        let mut bytes = Vec::new();
        file.take(max_bytes.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|e| invalid(format!("file read failed: {e}")))?;
        if bytes.len() as u64 > max_bytes {
            return Err(invalid(format!("file exceeds {max_bytes} bytes")));
        }
        Ok(bytes)
    }

    /// Create `rel` as a real directory under the root, rejecting symlinks on
    /// every existing component.
    pub fn ensure_dir(&self, rel: &str) -> Result<PathBuf, PluginError> {
        let rel = validate_relative_path(rel)?;
        self.ensure_dir_path(&rel)
    }

    fn ensure_dir_path(&self, rel: &Path) -> Result<PathBuf, PluginError> {
        let mut current = self.root.clone();
        for component in rel.components() {
            let Component::Normal(part) = component else {
                return Err(invalid("invalid_args: path component is invalid"));
            };
            current.push(part);
            match fs::symlink_metadata(&current) {
                Ok(meta) => {
                    if meta.file_type().is_symlink() {
                        return Err(invalid("path contains a symlink, which is not allowed"));
                    }
                    if !meta.is_dir() {
                        return Err(invalid("path component must be a directory"));
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    match fs::create_dir(&current) {
                        Ok(()) => {}
                        Err(create_err)
                            if create_err.kind() == std::io::ErrorKind::AlreadyExists => {}
                        Err(create_err) => {
                            return Err(invalid(format!("directory create failed: {create_err}")));
                        }
                    }
                    let meta = fs::symlink_metadata(&current)
                        .map_err(|e| invalid(format!("directory unreadable: {e}")))?;
                    if meta.file_type().is_symlink() || !meta.is_dir() {
                        return Err(invalid("path component must be a real directory"));
                    }
                }
                Err(err) => return Err(invalid(format!("directory metadata failed: {err}"))),
            }
        }
        let canonical = fs::canonicalize(&current)
            .map_err(|e| invalid(format!("directory unresolvable: {e}")))?;
        if !canonical.starts_with(&self.root) {
            return Err(invalid("path escapes the project dir"));
        }
        Ok(canonical)
    }

    /// Atomically write a bounded regular file under the root, creating safe
    /// parent directories as needed.
    pub fn write_atomic(
        &self,
        rel: &str,
        bytes: &[u8],
        max_bytes: u64,
    ) -> Result<PathBuf, PluginError> {
        if bytes.len() as u64 > max_bytes {
            return Err(invalid(format!("content exceeds {max_bytes} bytes")));
        }
        let rel_path = validate_relative_path(rel)?;
        let file_name = rel_path
            .file_name()
            .ok_or_else(|| invalid("invalid_args: path is required"))?;
        let parent = match rel_path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => self.ensure_dir_path(parent)?,
            _ => self.root.clone(),
        };
        let target = parent.join(file_name);
        if let Ok(meta) = fs::symlink_metadata(&target) {
            if meta.file_type().is_symlink() {
                return Err(invalid("target path is a symlink, which is not allowed"));
            }
            if !meta.is_file() {
                return Err(invalid("target path must be a regular file"));
            }
        }
        let mut temp_path = None;
        let mut file = None;
        for _ in 0..16 {
            let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let candidate = parent.join(format!(".gd-tmp-{}-{sequence}", std::process::id()));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)
            {
                Ok(opened) => {
                    temp_path = Some(candidate);
                    file = Some(opened);
                    break;
                }
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(invalid(format!("temp file create failed: {err}"))),
            }
        }
        let (Some(temp_path), Some(mut file)) = (temp_path, file) else {
            return Err(invalid("temp file create failed"));
        };
        let write_result = file
            .write_all(bytes)
            .and_then(|_| file.sync_all())
            .and_then(|_| fs::rename(&temp_path, &target));
        if let Err(err) = write_result {
            let _ = fs::remove_file(&temp_path);
            return Err(invalid(format!("file write failed: {err}")));
        }
        Ok(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("gd-safe-fs-{label}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn rejects_absolute_traversal_and_weird_paths() {
        for bad in [
            "",
            "  ",
            "/etc/passwd",
            "../outside",
            "a/../../b",
            "./x",
            "a//../b",
        ] {
            assert!(validate_relative_path(bad).is_err(), "{bad:?}");
        }
        assert!(validate_relative_path("drafts/ok.json").is_ok());
    }

    #[test]
    fn writes_reads_and_bounds_files() {
        let dir = temp_dir("basic");
        let root = SafeRoot::new(&dir).unwrap();
        let target = root
            .write_atomic("nested/dir/data.txt", b"hello", 16)
            .unwrap();
        assert!(target.starts_with(root.path()));
        assert_eq!(
            root.read_bounded("nested/dir/data.txt", 16).unwrap(),
            b"hello"
        );
        assert!(root.read_bounded("nested/dir/data.txt", 4).is_err());
        assert!(root
            .write_atomic("nested/dir/big.txt", b"12345", 4)
            .is_err());
        assert!(root
            .lstat("nested/dir/data.txt")
            .unwrap()
            .unwrap()
            .is_file());
        assert!(root.lstat("missing/file").unwrap().is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_escapes_for_reads_dirs_and_writes() {
        use std::os::unix::fs::symlink;
        let root_dir = temp_dir("root");
        let outside = temp_dir("outside");
        fs::write(outside.join("secret.txt"), b"secret").unwrap();
        let root = SafeRoot::new(&root_dir).unwrap();
        symlink(&outside, root_dir.join("linkdir")).unwrap();
        symlink(outside.join("secret.txt"), root_dir.join("linkfile")).unwrap();

        assert!(root.read_bounded("linkdir/secret.txt", 64).is_err());
        assert!(root.read_bounded("linkfile", 64).is_err());
        assert!(root.ensure_dir("linkdir/sub").is_err());
        assert!(root.write_atomic("linkdir/new.txt", b"x", 8).is_err());
        assert!(root.write_atomic("linkfile", b"x", 8).is_err());
        assert!(!outside.join("new.txt").exists());

        let outside_link = outside.join("root-link");
        symlink(&outside, &outside_link).unwrap();
        assert!(SafeRoot::new(&outside_link).is_err());
        let _ = fs::remove_dir_all(&root_dir);
        let _ = fs::remove_dir_all(&outside);
    }
}
