//! Owner-only AF_UNIX JSONL helper transport for MCP (helper socket server, PR #86).
//!
//! Connects to `~/.local/state/goldendive/native.sock` (or an explicit path),
//! validates owner-only socket permissions, sends one JSONL request with the
//! optional `GOLDENDIVE_HELPER_TOKEN` auth field and reads the matching reply.
//! Every connect/read/write is bounded by a timeout; failures map to structured
//! [`PlatformError`] variants (`Timeout`, `Protocol`, `Auth`, `Io`).
use std::path::{Path, PathBuf};
use std::time::Duration;

use gd_platform::{HelperReply, HelperRequest, PlatformError, StatePaths};

use crate::helper_backend::HelperCall;

/// Environment variable carrying the helper auth token (same as the native helper).
pub const HELPER_TOKEN_ENV: &str = "GOLDENDIVE_HELPER_TOKEN";
/// Default helper request timeout (connect-adjacent read/write budget).
pub const DEFAULT_HELPER_TIMEOUT: Duration = Duration::from_secs(5);
/// Maximum accepted helper line size (matching the helper's 1 MiB line cap).
pub const MAX_HELPER_LINE_BYTES: usize = 1024 * 1024;

/// Blocking helper JSONL client over an owner-only Unix socket.
#[derive(Debug, Clone)]
pub struct SocketHelperCall {
    path: PathBuf,
    timeout: Duration,
    auth_token: Option<String>,
}

impl SocketHelperCall {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            timeout: DEFAULT_HELPER_TIMEOUT,
            auth_token: None,
        }
    }

    /// Resolve the helper socket from `StatePaths::current()` and the auth token
    /// from `GOLDENDIVE_HELPER_TOKEN`. Missing HOME yields an `Io` error.
    pub fn from_env() -> Result<Self, PlatformError> {
        let paths = StatePaths::current().ok_or_else(|| {
            PlatformError::Io(
                "HOME/USERPROFILE is not set; cannot resolve the helper socket".into(),
            )
        })?;
        Ok(Self::new(paths.helper_socket).with_auth_token(auth_token_from_env()))
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn with_auth_token(mut self, token: Option<String>) -> Self {
        self.auth_token = token.filter(|value| !value.is_empty());
        self
    }

    pub fn socket_path(&self) -> &Path {
        &self.path
    }

    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    #[cfg(unix)]
    fn call_once(&self, request: &HelperRequest) -> Result<HelperReply, PlatformError> {
        use std::io::{BufReader, Write};
        use std::os::unix::net::UnixStream;

        validate_socket_path(&self.path)?;
        let stream = UnixStream::connect(&self.path)
            .map_err(|e| PlatformError::Io(format!("connect helper socket: {e}")))?;
        stream
            .set_read_timeout(Some(self.timeout))
            .and_then(|_| stream.set_write_timeout(Some(self.timeout)))
            .map_err(|e| PlatformError::Io(format!("set helper timeout: {e}")))?;
        let mut writer = stream
            .try_clone()
            .map_err(|e| PlatformError::Io(format!("clone helper socket: {e}")))?;

        let mut prepared = request.clone();
        if let Some(token) = &self.auth_token {
            prepared
                .args
                .insert("auth".into(), serde_json::Value::String(token.clone()));
        }
        let line = prepared.to_line();
        if line.len() > MAX_HELPER_LINE_BYTES {
            return Err(PlatformError::Protocol("helper request too long".into()));
        }
        writer
            .write_all(line.as_bytes())
            .and_then(|_| writer.write_all(b"\n"))
            .and_then(|_| writer.flush())
            .map_err(|e| classify_io("write helper request", e))?;

        let mut reader = BufReader::new(stream);
        let reply_line = read_line_bounded(&mut reader)?;
        let reply = gd_platform::parse_reply_line(reply_line.trim())?;
        if reply.id != prepared.id {
            return Err(PlatformError::Protocol(format!(
                "helper reply id {} does not match request id {}",
                reply.id, prepared.id
            )));
        }
        if !reply.ok && reply.code.as_deref() == Some("auth_failed") {
            return Err(PlatformError::Auth(
                reply
                    .error
                    .unwrap_or_else(|| "helper authentication failed".into()),
            ));
        }
        Ok(reply)
    }

    #[cfg(not(unix))]
    fn call_once(&self, _request: &HelperRequest) -> Result<HelperReply, PlatformError> {
        Err(PlatformError::Protocol(
            "helper socket transport requires a unix host".into(),
        ))
    }
}

impl HelperCall for SocketHelperCall {
    fn call(&self, request: HelperRequest) -> Result<HelperReply, PlatformError> {
        self.call_once(&request)
    }
}

fn auth_token_from_env() -> Option<String> {
    std::env::var(HELPER_TOKEN_ENV)
        .ok()
        .filter(|value| !value.is_empty())
}

#[cfg(unix)]
fn validate_socket_path(path: &Path) -> Result<(), PlatformError> {
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    let meta = std::fs::symlink_metadata(path)
        .map_err(|e| PlatformError::Io(format!("stat helper socket: {e}")))?;
    if meta.file_type().is_symlink() || !meta.file_type().is_socket() {
        return Err(PlatformError::Protocol(format!(
            "helper path {} is not a real socket",
            path.display()
        )));
    }
    let mode = meta.permissions().mode() & 0o777;
    if mode & 0o077 != 0 {
        return Err(PlatformError::Protocol(format!(
            "helper socket permissions {mode:o} are not owner-only"
        )));
    }
    Ok(())
}

#[cfg(unix)]
fn read_line_bounded<R: std::io::BufRead>(reader: &mut R) -> Result<String, PlatformError> {
    let mut out: Vec<u8> = Vec::new();
    loop {
        let buf = reader
            .fill_buf()
            .map_err(|e| classify_io("read helper reply", e))?;
        if buf.is_empty() {
            return Err(PlatformError::Io("helper closed connection".into()));
        }
        if let Some(pos) = buf.iter().position(|b| *b == b'\n') {
            if out.len() + pos > MAX_HELPER_LINE_BYTES {
                return Err(PlatformError::Protocol("helper reply too long".into()));
            }
            out.extend_from_slice(&buf[..pos]);
            reader.consume(pos + 1);
            return String::from_utf8(out)
                .map_err(|_| PlatformError::Protocol("helper reply is not UTF-8".into()));
        }
        if out.len() + buf.len() > MAX_HELPER_LINE_BYTES {
            return Err(PlatformError::Protocol("helper reply too long".into()));
        }
        let n = buf.len();
        out.extend_from_slice(buf);
        reader.consume(n);
    }
}

#[cfg(unix)]
fn classify_io(operation: &str, error: std::io::Error) -> PlatformError {
    match error.kind() {
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => PlatformError::Timeout,
        _ => PlatformError::Io(format!("{operation}: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_token_filtering_and_path_accessors() {
        let call = SocketHelperCall::new("/tmp/example.sock")
            .with_timeout(Duration::from_millis(50))
            .with_auth_token(Some("".into()));
        assert_eq!(call.socket_path(), Path::new("/tmp/example.sock"));
        assert_eq!(call.timeout(), Duration::from_millis(50));
        assert!(call.auth_token.is_none());
        let call = call.with_auth_token(Some("secret".into()));
        assert_eq!(call.auth_token.as_deref(), Some("secret"));
    }
}
