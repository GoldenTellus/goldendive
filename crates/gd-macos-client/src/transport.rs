use std::time::Duration;

use gd_platform::PlatformError;

/// Line-oriented helper transport (Unix socket on macOS; fake in tests).
pub trait HelperTransport {
    fn send_line(&mut self, line: &str) -> Result<(), PlatformError>;
    fn recv_line(&mut self) -> Result<String, PlatformError>;
}

#[cfg(unix)]
pub const MAX_HELPER_LINE_BYTES: usize = 1024 * 1024;
#[cfg(unix)]
pub const DEFAULT_HELPER_TIMEOUT: Duration = Duration::from_secs(5);

#[cfg(unix)]
pub struct UnixTransport {
    reader: std::io::BufReader<std::os::unix::net::UnixStream>,
    writer: std::os::unix::net::UnixStream,
}

#[cfg(unix)]
impl UnixTransport {
    pub fn connect(path: &std::path::Path) -> Result<Self, PlatformError> {
        Self::connect_with_timeout(path, DEFAULT_HELPER_TIMEOUT)
    }

    /// Connect to a real, owner-only Unix socket with read/write timeouts.
    pub fn connect_with_timeout(
        path: &std::path::Path,
        timeout: Duration,
    ) -> Result<Self, PlatformError> {
        use std::os::unix::fs::{FileTypeExt, PermissionsExt};
        let meta = std::fs::symlink_metadata(path)
            .map_err(|e| PlatformError::Io(format!("stat {}: {e}", path.display())))?;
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
        let stream = std::os::unix::net::UnixStream::connect(path)
            .map_err(|e| PlatformError::Io(format!("connect {}: {e}", path.display())))?;
        stream
            .set_read_timeout(Some(timeout))
            .and_then(|_| stream.set_write_timeout(Some(timeout)))
            .map_err(|e| PlatformError::Io(format!("set timeout: {e}")))?;
        let writer = stream
            .try_clone()
            .map_err(|e| PlatformError::Io(format!("clone socket: {e}")))?;
        Ok(Self {
            reader: std::io::BufReader::new(stream),
            writer,
        })
    }
}

#[cfg(unix)]
impl HelperTransport for UnixTransport {
    fn send_line(&mut self, line: &str) -> Result<(), PlatformError> {
        use std::io::Write;
        if line.len() > MAX_HELPER_LINE_BYTES {
            return Err(PlatformError::Protocol("helper request too long".into()));
        }
        writeln!(self.writer, "{line}").map_err(|e| PlatformError::Io(format!("write: {e}")))?;
        self.writer
            .flush()
            .map_err(|e| PlatformError::Io(format!("flush: {e}")))
    }
    fn recv_line(&mut self) -> Result<String, PlatformError> {
        use std::io::BufRead;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let buf = self
                .reader
                .fill_buf()
                .map_err(|e| PlatformError::Io(format!("read: {e}")))?;
            if buf.is_empty() {
                return Err(PlatformError::Io("helper closed connection".into()));
            }
            if let Some(pos) = buf.iter().position(|b| *b == b'\n') {
                if out.len() + pos > MAX_HELPER_LINE_BYTES {
                    return Err(PlatformError::Protocol("helper reply too long".into()));
                }
                out.extend_from_slice(&buf[..pos]);
                self.reader.consume(pos + 1);
                return String::from_utf8(out)
                    .map_err(|_| PlatformError::Protocol("helper reply is not UTF-8".into()));
            }
            if out.len() + buf.len() > MAX_HELPER_LINE_BYTES {
                return Err(PlatformError::Protocol("helper reply too long".into()));
            }
            out.extend_from_slice(buf);
            let n = buf.len();
            self.reader.consume(n);
        }
    }
}
