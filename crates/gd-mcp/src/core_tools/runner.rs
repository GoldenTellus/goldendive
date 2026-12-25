//! Static-argv process runner abstraction for core tools.
//!
//! The real runner never goes through a shell: callers pass a fixed executable
//! path plus argument vectors (user values are always argv items). Execution is
//! bounded by a timeout and an output cap.
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerRequest {
    pub program: &'static str,
    pub args: Vec<String>,
    pub timeout_ms: u64,
    pub max_output_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
}

impl CommandOutput {
    pub fn success(stdout: impl Into<String>) -> Self {
        Self {
            status: 0,
            stdout: stdout.into(),
            stderr: String::new(),
            stdout_truncated: false,
            stderr_truncated: false,
        }
    }

    pub fn failure(status: i32, stderr: impl Into<String>) -> Self {
        Self {
            status,
            stdout: String::new(),
            stderr: stderr.into(),
            stdout_truncated: false,
            stderr_truncated: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunnerError {
    Spawn(String),
    Timeout,
    OutputLimit,
    Io(String),
}

/// Injectable command runner (real OS process or test fake).
pub trait AppleScriptRunner: Send + Sync {
    fn run(&self, request: &RunnerRequest) -> Result<CommandOutput, RunnerError>;
}

impl<T: AppleScriptRunner + ?Sized> AppleScriptRunner for Arc<T> {
    fn run(&self, request: &RunnerRequest) -> Result<CommandOutput, RunnerError> {
        (**self).run(request)
    }
}

/// Real runner using static argv processes (no shell) with timeout/output caps.
pub struct SystemRunner;

impl AppleScriptRunner for SystemRunner {
    fn run(&self, request: &RunnerRequest) -> Result<CommandOutput, RunnerError> {
        let mut child = Command::new(request.program)
            .args(&request.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| RunnerError::Spawn(error.to_string()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| RunnerError::Io("missing stdout pipe".into()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| RunnerError::Io("missing stderr pipe".into()))?;
        let cap = request.max_output_bytes.max(1);
        let exceeded = Arc::new(AtomicBool::new(false));
        let out_reader = spawn_reader(stdout, cap, exceeded.clone());
        let err_reader = spawn_reader(stderr, cap, exceeded.clone());
        let timeout = Duration::from_millis(request.timeout_ms.max(1));
        let started = Instant::now();
        let status = loop {
            if exceeded.load(Ordering::SeqCst) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = out_reader.join();
                let _ = err_reader.join();
                return Err(RunnerError::OutputLimit);
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if started.elapsed() >= timeout => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_reader.join();
                    let _ = err_reader.join();
                    return Err(RunnerError::Timeout);
                }
                Ok(None) => thread::sleep(Duration::from_millis(10)),
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_reader.join();
                    let _ = err_reader.join();
                    return Err(RunnerError::Io(error.to_string()));
                }
            }
        };
        let (stdout, stdout_truncated) = out_reader
            .join()
            .map_err(|_| RunnerError::Io("stdout reader panicked".into()))?;
        let (stderr, stderr_truncated) = err_reader
            .join()
            .map_err(|_| RunnerError::Io("stderr reader panicked".into()))?;
        if stdout_truncated || stderr_truncated {
            return Err(RunnerError::OutputLimit);
        }
        Ok(CommandOutput {
            status: status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
            stdout_truncated: false,
            stderr_truncated: false,
        })
    }
}

fn spawn_reader<R: Read + Send + 'static>(
    mut reader: R,
    cap: usize,
    exceeded: Arc<AtomicBool>,
) -> thread::JoinHandle<(Vec<u8>, bool)> {
    thread::spawn(move || {
        let mut out = Vec::new();
        let mut buffer = [0u8; 8192];
        let mut truncated = false;
        loop {
            match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    if out.len() + n > cap {
                        let keep = cap.saturating_sub(out.len());
                        out.extend_from_slice(&buffer[..keep]);
                        truncated = true;
                        exceeded.store(true, Ordering::SeqCst);
                        break;
                    }
                    out.extend_from_slice(&buffer[..n]);
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        (out, truncated)
    })
}
