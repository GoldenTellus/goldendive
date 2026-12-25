//! Generic stdio JSONL channel backend: one JSON request line in, one JSON
//! response line out. Executes configured argv directly (never via a shell),
//! bounds stdout, enforces the timeout and kills the child on timeout/exit.
use std::io::{BufReader, Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{json, Value};

use crate::channel::backend::{BackendCall, BackendError, ChannelBackend};
use crate::channel::types::CHANNEL_PROTOCOL;
use crate::channel::types::{ChannelError, DEFAULT_STDIO_TIMEOUT};

pub const MAX_ARGS: usize = 32;
pub const MAX_ARG_CHARS: usize = 1024;
pub const DEFAULT_MAX_LINE_BYTES: usize = 256 * 1024;
pub const DEFAULT_MAX_OUTPUT_BYTES: usize = 512 * 1024;

/// Configured argv for a stdio backend (from App config, never from tool args).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StdioBackendConfig {
    pub program: String,
    pub args: Vec<String>,
    pub timeout: Duration,
    pub max_line_bytes: usize,
    pub max_output_bytes: usize,
}

impl StdioBackendConfig {
    pub fn new(program: impl Into<String>, args: Vec<String>) -> Self {
        Self {
            program: program.into(),
            args,
            timeout: DEFAULT_STDIO_TIMEOUT,
            max_line_bytes: DEFAULT_MAX_LINE_BYTES,
            max_output_bytes: DEFAULT_MAX_OUTPUT_BYTES,
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn with_limits(mut self, max_line_bytes: usize, max_output_bytes: usize) -> Self {
        self.max_line_bytes = max_line_bytes;
        self.max_output_bytes = max_output_bytes;
        self
    }

    fn validate(&self) -> Result<(), ChannelError> {
        let program = self.program.trim();
        if program.is_empty() || program.contains('\0') {
            return Err(ChannelError::invalid("stdio program must be non-empty"));
        }
        if self.args.len() > MAX_ARGS {
            return Err(ChannelError::invalid(format!(
                "stdio args must be at most {MAX_ARGS}"
            )));
        }
        if self
            .args
            .iter()
            .any(|arg| arg.contains('\0') || arg.chars().count() > MAX_ARG_CHARS)
        {
            return Err(ChannelError::invalid(
                "stdio args contain NUL or exceed the length limit",
            ));
        }
        if self.timeout.is_zero() {
            return Err(ChannelError::invalid("stdio timeout must be positive"));
        }
        if self.max_line_bytes == 0
            || self.max_output_bytes == 0
            || self.max_line_bytes > self.max_output_bytes
        {
            return Err(ChannelError::invalid("stdio output limits are invalid"));
        }
        Ok(())
    }
}

/// One-shot stdio JSONL backend. Each `invoke` spawns `program args...`,
/// writes one request line and reads at most one bounded response line.
pub struct StdioJsonlBackend {
    config: StdioBackendConfig,
}

impl StdioJsonlBackend {
    pub fn new(config: StdioBackendConfig) -> Result<Self, ChannelError> {
        config.validate()?;
        Ok(Self { config })
    }

    pub fn config(&self) -> &StdioBackendConfig {
        &self.config
    }
}

impl ChannelBackend for StdioJsonlBackend {
    fn invoke(&self, call: &BackendCall) -> Result<Value, BackendError> {
        let timeout = call.timeout.min(self.config.timeout);
        let request = json!({
            "protocol": CHANNEL_PROTOCOL,
            "id": call.call_id,
            "channel_id": call.channel_id,
            "tool": call.tool,
            "arguments": call.arguments,
            "run_id": call.run_id,
            "timeout_ms": call.timeout.as_millis().min(u128::from(u64::MAX)) as u64,
        });
        let line = serde_json::to_string(&request)
            .map_err(|_| BackendError::Failed("cannot encode channel request".into()))?;
        let mut child = Command::new(&self.config.program)
            .args(&self.config.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| {
                BackendError::Unavailable("channel backend program could not be started".into())
            })?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| BackendError::Failed("channel stdin unavailable".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| BackendError::Failed("channel stdout unavailable".into()))?;
        let max_line = self.config.max_line_bytes;
        let max_output = self.config.max_output_bytes;
        let (tx, rx) = mpsc::sync_channel(1);
        let reader_limit = max_line.min(max_output);
        std::thread::Builder::new()
            .name("gd-channel-stdio".into())
            .spawn(move || {
                let write = stdin
                    .write_all(line.as_bytes())
                    .and_then(|_| stdin.write_all(b"\n"))
                    .and_then(|_| stdin.flush());
                drop(stdin);
                let outcome = match write {
                    Err(_) => Err(BackendError::Failed(
                        "channel backend stdin write failed".into(),
                    )),
                    Ok(()) => read_bounded_line(stdout, reader_limit),
                };
                let _ = tx.send(outcome);
            })
            .map_err(|_| BackendError::Failed("cannot spawn channel reader".into()))?;
        let outcome = match rx.recv_timeout(timeout) {
            Ok(outcome) => outcome,
            Err(mpsc::RecvTimeoutError::Timeout) => Err(BackendError::Timeout),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(BackendError::Failed(
                "channel backend reader stopped".into(),
            )),
        };
        let _ = child.kill();
        let _ = child.wait();
        let bytes = outcome?;
        parse_response(&bytes, &call.call_id)
    }
}

fn read_bounded_line(
    stdout: std::process::ChildStdout,
    limit: usize,
) -> Result<Vec<u8>, BackendError> {
    let mut reader = BufReader::new(stdout);
    let mut out: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if let Some(pos) = chunk[..n].iter().position(|byte| *byte == b'\n') {
                    if out.len().saturating_add(pos) > limit {
                        return Err(BackendError::Failed(
                            "channel backend output exceeds the size limit".into(),
                        ));
                    }
                    out.extend_from_slice(&chunk[..pos]);
                    break;
                }
                out.extend_from_slice(&chunk[..n]);
                if out.len() > limit {
                    return Err(BackendError::Failed(
                        "channel backend output exceeds the size limit".into(),
                    ));
                }
            }
            Err(_) => {
                return Err(BackendError::Failed(
                    "channel backend stdout read failed".into(),
                ))
            }
        }
    }
    if out.is_empty() {
        return Err(BackendError::Failed(
            "channel backend returned no response".into(),
        ));
    }
    Ok(out)
}

fn parse_response(bytes: &[u8], call_id: &str) -> Result<Value, BackendError> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|_| BackendError::Failed("channel backend returned malformed JSON".into()))?;
    let object = value
        .as_object()
        .ok_or_else(|| BackendError::Failed("channel backend response must be an object".into()))?;
    if let Some(id) = object.get("id").and_then(Value::as_str) {
        if id != call_id {
            return Err(BackendError::Failed(
                "channel backend response id mismatch".into(),
            ));
        }
    }
    match object.get("ok").and_then(Value::as_bool) {
        Some(true) => document_result(object),
        Some(false) => Err(parse_backend_error(object.get("error"))),
        None => Err(BackendError::Failed(
            "channel backend response missing ok".into(),
        )),
    }
}

fn document_result(object: &serde_json::Map<String, Value>) -> Result<Value, BackendError> {
    match object.get("result") {
        Some(Value::Object(_)) | Some(Value::String(_)) => Ok(object["result"].clone()),
        Some(Value::Null) | None => Ok(json!({})),
        _ => Err(BackendError::Failed(
            "channel backend result must be an object or string".into(),
        )),
    }
}

fn parse_backend_error(error: Option<&Value>) -> BackendError {
    let Some(error) = error.and_then(Value::as_object) else {
        return BackendError::Failed("channel backend reported an error".into());
    };
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("channel backend reported an error");
    BackendError::Rejected {
        code: "channel_tool_error",
        message: message.to_string(),
    }
}
