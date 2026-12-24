use gd_platform::PlatformError;

/// Line-oriented helper transport (Unix socket on macOS; fake in tests).
pub trait HelperTransport {
    fn send_line(&mut self, line: &str) -> Result<(), PlatformError>;
    fn recv_line(&mut self) -> Result<String, PlatformError>;
}

#[cfg(unix)]
pub struct UnixTransport {
    reader: std::io::BufReader<std::os::unix::net::UnixStream>,
    writer: std::os::unix::net::UnixStream,
}

#[cfg(unix)]
impl UnixTransport {
    pub fn connect(path: &std::path::Path) -> Result<Self, PlatformError> {
        let stream = std::os::unix::net::UnixStream::connect(path)
            .map_err(|e| PlatformError::Io(format!("connect {}: {e}", path.display())))?;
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
        writeln!(self.writer, "{line}").map_err(|e| PlatformError::Io(format!("write: {e}")))?;
        self.writer
            .flush()
            .map_err(|e| PlatformError::Io(format!("flush: {e}")))
    }
    fn recv_line(&mut self) -> Result<String, PlatformError> {
        use std::io::BufRead;
        let mut line = String::new();
        let n = self
            .reader
            .read_line(&mut line)
            .map_err(|e| PlatformError::Io(format!("read: {e}")))?;
        if n == 0 {
            return Err(PlatformError::Io("helper closed connection".into()));
        }
        Ok(line)
    }
}
