//! Injectable process spawning abstraction and bounded stdout/stderr capture.
//!
//! The real spawner uses `std::process::Command` directly with an argv vector
//! (no shell). Tests inject a fake spawner so no real app/helper process is
//! spawned in CI.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

pub const MAX_CAPTURE_BYTES: usize = 8 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessStatus {
    pub code: Option<i32>,
    pub success: bool,
}

impl ProcessStatus {
    pub fn describe(&self) -> String {
        match self.code {
            Some(code) => format!("exit code {code}"),
            None => "terminated by signal".into(),
        }
    }
}

/// Safe argv/env specification for spawning the helper. Never derives Debug
/// because `env` carries the helper auth token.
#[derive(Clone, PartialEq, Eq)]
pub struct SpawnSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CapturedOutput {
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
}

impl CapturedOutput {
    pub fn combined(&self) -> String {
        let mut out = String::new();
        if !self.stdout.is_empty() {
            out.push_str("stdout: ");
            out.push_str(&self.stdout);
        }
        if !self.stderr.is_empty() {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str("stderr: ");
            out.push_str(&self.stderr);
        }
        out
    }
}

pub trait ChildProcess: Send {
    fn pid(&self) -> u32;
    fn try_wait(&mut self) -> Result<Option<ProcessStatus>, String>;
    /// Graceful termination signal (SIGTERM on Unix).
    fn terminate(&mut self) -> Result<(), String>;
    /// Forceful kill (SIGKILL on Unix).
    fn kill(&mut self) -> Result<(), String>;
    fn output(&self) -> CapturedOutput;
}

pub trait ProcessSpawner: Send + Sync {
    fn spawn(&self, spec: &SpawnSpec) -> Result<Box<dyn ChildProcess>, String>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct StdProcessSpawner;

impl ProcessSpawner for StdProcessSpawner {
    fn spawn(&self, spec: &SpawnSpec) -> Result<Box<dyn ChildProcess>, String> {
        let mut command = Command::new(&spec.program);
        command
            .args(&spec.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in &spec.env {
            command.env(key, value);
        }
        let mut child = command
            .spawn()
            .map_err(|error| format!("spawn {}: {error}", spec.program.display()))?;
        let stdout = child
            .stdout
            .take()
            .map(|pipe| BoundedCapture::spawn(pipe, MAX_CAPTURE_BYTES));
        let stderr = child
            .stderr
            .take()
            .map(|pipe| BoundedCapture::spawn(pipe, MAX_CAPTURE_BYTES));
        Ok(Box::new(StdChild {
            child,
            stdout,
            stderr,
        }))
    }
}

struct StdChild {
    child: Child,
    stdout: Option<BoundedCapture>,
    stderr: Option<BoundedCapture>,
}

impl ChildProcess for StdChild {
    fn pid(&self) -> u32 {
        self.child.id()
    }

    fn try_wait(&mut self) -> Result<Option<ProcessStatus>, String> {
        let status = self
            .child
            .try_wait()
            .map_err(|error| format!("wait helper process: {error}"))?;
        Ok(status.map(|status| ProcessStatus {
            code: status.code(),
            success: status.success(),
        }))
    }

    fn terminate(&mut self) -> Result<(), String> {
        #[cfg(unix)]
        {
            extern "C" {
                fn kill(pid: i32, sig: i32) -> i32;
            }
            const SIGTERM: i32 = 15;
            let pid = self.child.id() as i32;
            // SAFETY: kill(2) with a pid owned by this process has no memory
            // preconditions; failure is reported by return value/errno.
            let rc = unsafe { kill(pid, SIGTERM) };
            if rc == 0 {
                return Ok(());
            }
            let error = std::io::Error::last_os_error();
            match error.raw_os_error() {
                Some(3) => Ok(()), // ESRCH: already gone
                _ => Err(format!("SIGTERM helper failed: {error}")),
            }
        }
        #[cfg(not(unix))]
        {
            self.child
                .kill()
                .map_err(|error| format!("terminate helper failed: {error}"))
        }
    }

    fn kill(&mut self) -> Result<(), String> {
        self.child
            .kill()
            .map_err(|error| format!("kill helper failed: {error}"))
    }

    fn output(&self) -> CapturedOutput {
        let stdout = self
            .stdout
            .as_ref()
            .map(BoundedCapture::snapshot)
            .unwrap_or_default();
        let stderr = self
            .stderr
            .as_ref()
            .map(BoundedCapture::snapshot)
            .unwrap_or_default();
        CapturedOutput {
            truncated: stdout.truncated || stderr.truncated,
            stdout: stdout.text,
            stderr: stderr.text,
        }
    }
}

#[derive(Default)]
struct CaptureBuffer {
    bytes: Vec<u8>,
    truncated: bool,
}

pub struct BoundedCapture {
    shared: Arc<Mutex<CaptureBuffer>>,
}

impl BoundedCapture {
    pub fn spawn<R: Read + Send + 'static>(mut reader: R, limit: usize) -> Self {
        let shared = Arc::new(Mutex::new(CaptureBuffer::default()));
        let shared_for_thread = shared.clone();
        thread::spawn(move || {
            let mut chunk = [0u8; 1024];
            loop {
                match reader.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(count) => {
                        let Ok(mut buffer) = shared_for_thread.lock() else {
                            break;
                        };
                        let remaining = limit.saturating_sub(buffer.bytes.len());
                        let take = remaining.min(count);
                        if take > 0 {
                            buffer.bytes.extend_from_slice(&chunk[..take]);
                        }
                        if take < count {
                            buffer.truncated = true;
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        });
        Self { shared }
    }

    fn snapshot(&self) -> CaptureSnapshot {
        self.shared
            .lock()
            .map(|buffer| CaptureSnapshot {
                text: String::from_utf8_lossy(&buffer.bytes).into_owned(),
                truncated: buffer.truncated,
            })
            .unwrap_or_default()
    }
}

#[derive(Default)]
struct CaptureSnapshot {
    text: String,
    truncated: bool,
}

/// Read at most `limit` bytes from a reader (exposed for hermetic capture tests).
pub fn capture_reader<R: Read>(mut reader: R, limit: usize) -> CapturedOutput {
    let mut bytes = Vec::new();
    let mut truncated = false;
    let mut chunk = [0u8; 512];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(count) => {
                let remaining = limit.saturating_sub(bytes.len());
                let take = remaining.min(count);
                bytes.extend_from_slice(&chunk[..take]);
                if take < count {
                    truncated = true;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    CapturedOutput {
        stdout: String::from_utf8_lossy(&bytes).into_owned(),
        stderr: String::new(),
        truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn bounded_capture_truncates_and_decodes() {
        let input = vec![b'a'; 1000];
        let captured = capture_reader(Cursor::new(input), 128);
        assert_eq!(captured.stdout.len(), 128);
        assert!(captured.truncated);
        assert!(captured.stdout.bytes().all(|byte| byte == b'a'));
        let small = capture_reader(Cursor::new(b"hello".to_vec()), 128);
        assert_eq!(small.stdout, "hello");
        assert!(!small.truncated);
    }

    #[test]
    fn spawn_spec_keeps_argv_separate() {
        let spec = SpawnSpec {
            program: PathBuf::from("/tmp/app"),
            args: vec!["--helper".into(), "--socket".into(), "/tmp/x.sock".into()],
            env: vec![("GOLDENDIVE_HELPER_TOKEN".into(), "secret".into())],
        };
        assert_eq!(spec.args.len(), 3);
        assert!(!spec.args.iter().any(|arg| arg == "-c" || arg == "/bin/sh"));
        assert_eq!(spec.program, PathBuf::from("/tmp/app"));
    }
}
