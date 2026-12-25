//! Socket path resolution/preparation, owner-only validation, identity checks
//! and the authenticated JSONL `shutdown` request used by graceful stop.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;

use crate::probe;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExistingSocket {
    Missing,
    Valid(SocketIdentity),
    Invalid { code: &'static str, detail: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SocketIdentity {
    pub dev: u64,
    pub ino: u64,
    pub uid: u32,
}

pub const MAX_SOCKET_PATH_BYTES: usize = 103;

/// Resolve the helper socket path: explicit argument, env override, then
/// `StatePaths`-consistent default (`~/.local/state/goldendive/native.sock`).
pub fn resolve_socket_path(
    explicit: Option<&str>,
    env_override: Option<&str>,
    home: Option<&Path>,
) -> Result<PathBuf, (&'static str, String)> {
    let raw = match explicit.filter(|value| !value.trim().is_empty()) {
        Some(value) => value.trim().to_string(),
        None => match env_override.filter(|value| !value.trim().is_empty()) {
            Some(value) => value.trim().to_string(),
            None => {
                let path = probe::helper_socket_path_for(home, None).ok_or((
                    "socket_unavailable",
                    "helper socket path unavailable: HOME is not set and no socket override was given"
                        .to_string(),
                ))?;
                path.to_string_lossy().into_owned()
            }
        },
    };
    validate_socket_path_string(&raw)?;
    Ok(PathBuf::from(raw))
}

pub fn validate_socket_path_string(raw: &str) -> Result<(), (&'static str, String)> {
    if raw.is_empty() {
        return Err(("invalid_socket_path", "socket path is empty".into()));
    }
    let path = Path::new(raw);
    if !path.is_absolute() {
        return Err((
            "invalid_socket_path",
            format!("socket path must be absolute: {raw}"),
        ));
    }
    if raw.contains('\0') || raw.chars().any(|ch| ch.is_control()) {
        return Err((
            "invalid_socket_path",
            "socket path contains control characters".into(),
        ));
    }
    #[cfg(unix)]
    if raw.len() > MAX_SOCKET_PATH_BYTES {
        return Err((
            "invalid_socket_path",
            format!(
                "socket path is {} bytes; Unix domain sockets allow at most {MAX_SOCKET_PATH_BYTES}",
                raw.len()
            ),
        ));
    }
    Ok(())
}

/// Ensure the socket parent directory exists, is a real owner-owned directory
/// (not a symlink) and has owner-only 0700 permissions.
pub fn prepare_socket_dir(socket_path: &Path) -> Result<PathBuf, (&'static str, String)> {
    let parent = socket_path.parent().ok_or((
        "invalid_socket_path",
        "socket path has no parent directory".to_string(),
    ))?;
    if parent.as_os_str().is_empty() {
        return Err((
            "invalid_socket_path",
            "socket path has no parent directory".to_string(),
        ));
    }
    if parent.exists() || std::fs::symlink_metadata(parent).is_ok() {
        check_directory(parent)?;
    } else {
        std::fs::create_dir_all(parent).map_err(|error| {
            (
                "socket_dir_failed",
                format!("cannot create socket dir {}: {error}", parent.display()),
            )
        })?;
        check_directory(parent)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::symlink_metadata(parent)
            .map_err(|error| {
                (
                    "socket_dir_failed",
                    format!("cannot inspect socket dir {}: {error}", parent.display()),
                )
            })?
            .permissions()
            .mode()
            & 0o777;
        if mode != 0o700 {
            std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700)).map_err(
                |error| {
                    (
                        "socket_dir_failed",
                        format!(
                            "cannot chmod socket dir {} to 0700: {error}",
                            parent.display()
                        ),
                    )
                },
            )?;
        }
    }
    Ok(parent.to_path_buf())
}

#[cfg(unix)]
fn check_directory(parent: &Path) -> Result<(), (&'static str, String)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::symlink_metadata(parent).map_err(|error| {
        (
            "socket_dir_failed",
            format!("cannot inspect socket dir {}: {error}", parent.display()),
        )
    })?;
    if meta.file_type().is_symlink() {
        return Err((
            "insecure_socket_dir",
            format!("socket dir {} must not be a symlink", parent.display()),
        ));
    }
    if !meta.is_dir() {
        return Err((
            "socket_dir_failed",
            format!("socket parent {} is not a directory", parent.display()),
        ));
    }
    let uid = probe::current_uid();
    if meta.uid() != uid {
        return Err((
            "insecure_socket_dir",
            format!(
                "socket dir {} is owned by uid {}, expected {uid}",
                parent.display(),
                meta.uid()
            ),
        ));
    }
    Ok(())
}

#[cfg(not(unix))]
fn check_directory(parent: &Path) -> Result<(), (&'static str, String)> {
    let meta = std::fs::symlink_metadata(parent).map_err(|error| {
        (
            "socket_dir_failed",
            format!("cannot inspect socket dir {}: {error}", parent.display()),
        )
    })?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err((
            "socket_dir_failed",
            format!("socket parent {} is not a real directory", parent.display()),
        ));
    }
    Ok(())
}

/// Inspect an existing path without following symlinks. A valid socket must be
/// a real Unix socket owned by the current UID with no group/other bits.
pub fn inspect_existing_socket(path: &Path) -> ExistingSocket {
    #[cfg(unix)]
    {
        use std::io::ErrorKind;
        use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
        let meta = match std::fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(error) if error.kind() == ErrorKind::NotFound => return ExistingSocket::Missing,
            Err(error) => {
                return ExistingSocket::Invalid {
                    code: "socket_unavailable",
                    detail: format!("cannot inspect socket {}: {error}", path.display()),
                }
            }
        };
        if meta.file_type().is_symlink() || !meta.file_type().is_socket() {
            return ExistingSocket::Invalid {
                code: "invalid_socket",
                detail: format!("path {} is not a real Unix socket", path.display()),
            };
        }
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return ExistingSocket::Invalid {
                code: "insecure_socket",
                detail: format!(
                    "socket {} has permissions {mode:o}, expected owner-only (0600 or stricter)",
                    path.display()
                ),
            };
        }
        let uid = probe::current_uid();
        if meta.uid() != uid {
            return ExistingSocket::Invalid {
                code: "insecure_socket",
                detail: format!(
                    "socket {} is owned by uid {}, expected {uid}",
                    path.display(),
                    meta.uid()
                ),
            };
        }
        ExistingSocket::Valid(SocketIdentity {
            dev: meta.dev(),
            ino: meta.ino(),
            uid: meta.uid(),
        })
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        ExistingSocket::Invalid {
            code: "unsupported",
            detail: "helper sockets are only implemented on Unix".into(),
        }
    }
}

/// Remove the socket path only when it is still the same owner-only socket
/// inode we observed (or when the helper created it during this start).
pub fn remove_socket_if_owned(path: &Path, expected: Option<SocketIdentity>) -> bool {
    match inspect_existing_socket(path) {
        ExistingSocket::Valid(current) => {
            if expected.is_some_and(|expected| expected != current) {
                return false;
            }
            std::fs::remove_file(path).is_ok()
        }
        _ => false,
    }
}

/// Send an authenticated `shutdown` JSONL request over the owner-only socket.
/// Returns Ok only when the helper answered `ok:true`.
pub fn shutdown_helper(socket_path: &Path, token: &str, timeout: Duration) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::io::{BufRead, BufReader, Read, Write};
        use std::os::unix::net::UnixStream;
        use std::time::Instant;

        match inspect_existing_socket(socket_path) {
            ExistingSocket::Valid(_) => {}
            ExistingSocket::Missing => return Err("helper socket is missing".into()),
            ExistingSocket::Invalid { code, detail } => {
                return Err(format!("helper socket rejected ({code}): {detail}"))
            }
        }
        let stream = UnixStream::connect(socket_path)
            .map_err(|error| format!("connect helper socket for shutdown: {error}"))?;
        stream
            .set_read_timeout(Some(timeout))
            .and_then(|_| stream.set_write_timeout(Some(timeout)))
            .map_err(|error| format!("set shutdown timeout: {error}"))?;
        let request = serde_json::json!({
            "id": 1u64,
            "op": "shutdown",
            "auth": token,
        });
        let mut writer = stream
            .try_clone()
            .map_err(|error| format!("clone helper socket: {error}"))?;
        writer
            .write_all(request.to_string().as_bytes())
            .and_then(|_| writer.write_all(b"\n"))
            .and_then(|_| writer.flush())
            .map_err(|error| format!("write shutdown request: {error}"))?;

        let deadline = Instant::now() + timeout;
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or_else(|| "shutdown reply timed out".to_string())?;
            if remaining.is_zero() {
                return Err("shutdown reply timed out".into());
            }
            // Bound the read so a malformed/external helper cannot make us
            // allocate unbounded memory.
            let mut limited = (&mut reader).take(4096);
            line.clear();
            let read = limited
                .read_line(&mut line)
                .map_err(|error| format!("read shutdown reply: {error}"))?;
            if read == 0 {
                return Err("helper closed connection without a shutdown reply".into());
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let value: serde_json::Value = serde_json::from_str(trimmed)
                .map_err(|error| format!("malformed shutdown reply: {error}"))?;
            let ok = value.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
            if ok {
                return Ok(());
            }
            let code = value
                .get("code")
                .and_then(|v| v.as_str())
                .unwrap_or("helper_error");
            return Err(format!("helper rejected shutdown ({code})"));
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (socket_path, token, timeout);
        Err("helper shutdown is only implemented on Unix".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_socket_path_prefers_explicit_then_env_then_home() {
        let home = Path::new("/Users/alice");
        assert_eq!(
            resolve_socket_path(
                Some("/tmp/explicit.sock"),
                Some("/tmp/env.sock"),
                Some(home)
            ),
            Ok(PathBuf::from("/tmp/explicit.sock"))
        );
        assert_eq!(
            resolve_socket_path(None, Some("/tmp/env.sock"), Some(home)),
            Ok(PathBuf::from("/tmp/env.sock"))
        );
        assert_eq!(
            resolve_socket_path(None, None, Some(home)),
            Ok(PathBuf::from(
                "/Users/alice/.local/state/goldendive/native.sock"
            ))
        );
        assert!(resolve_socket_path(None, None, None).is_err());
        assert_eq!(
            resolve_socket_path(Some("relative.sock"), None, Some(home))
                .expect_err("relative rejected")
                .0,
            "invalid_socket_path"
        );
        let long = format!("/{}", "x".repeat(120));
        assert_eq!(
            resolve_socket_path(Some(&long), None, Some(home))
                .expect_err("overlong rejected")
                .0,
            "invalid_socket_path"
        );
    }

    #[test]
    fn prepare_socket_dir_creates_owner_only_parent_and_rejects_symlink() {
        use std::os::unix::fs::PermissionsExt;
        let base = PathBuf::from(format!("/tmp/gd-helper-sock-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let socket = base.join("nested").join("h.sock");
        let parent = prepare_socket_dir(&socket).expect("prepare dir");
        let mode = std::fs::symlink_metadata(&parent)
            .expect("meta")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o700);

        let link_parent = base.join("link");
        std::os::unix::fs::symlink(&parent, &link_parent).expect("symlink");
        let err = prepare_socket_dir(&link_parent.join("x.sock")).expect_err("symlink rejected");
        assert_eq!(err.0, "insecure_socket_dir");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn inspect_existing_socket_classifies_missing_valid_and_insecure() {
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::net::UnixListener;
        let dir = PathBuf::from(format!("/tmp/gd-helper-inspect-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("h.sock");
        assert_eq!(inspect_existing_socket(&path), ExistingSocket::Missing);
        let listener = UnixListener::bind(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(matches!(
            inspect_existing_socket(&path),
            ExistingSocket::Valid(_)
        ));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o666)).unwrap();
        assert!(matches!(
            inspect_existing_socket(&path),
            ExistingSocket::Invalid {
                code: "insecure_socket",
                ..
            }
        ));
        drop(listener);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shutdown_helper_sends_auth_and_parses_ack() {
        use std::io::{BufRead, BufReader, Write};
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::net::UnixListener;
        let dir = PathBuf::from(format!("/tmp/gd-helper-shutdown-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("h.sock");
        let listener = UnixListener::bind(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let value: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
            assert_eq!(value["op"], "shutdown");
            assert_eq!(value["auth"], "shutdown-token");
            let mut stream = stream;
            stream
                .write_all(b"{\"id\":1,\"ok\":true,\"shutdown\":true}\n")
                .unwrap();
            stream.flush().unwrap();
        });
        shutdown_helper(&path, "shutdown-token", Duration::from_millis(500)).expect("shutdown ok");
        server.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shutdown_helper_errors_do_not_include_token() {
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::net::UnixListener;
        let dir = PathBuf::from(format!(
            "/tmp/gd-helper-shutdown-err-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("h.sock");
        let listener = UnixListener::bind(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            drop(stream);
        });
        let err = shutdown_helper(&path, "super-secret-token", Duration::from_millis(300))
            .expect_err("closed socket");
        assert!(!err.contains("super-secret-token"));
        server.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
