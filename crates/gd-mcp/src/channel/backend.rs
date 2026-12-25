//! Injectable channel backend boundary and backend errors.
use std::time::Duration;

use serde_json::Value;

/// One tool invocation forwarded to a channel backend.
#[derive(Debug, Clone, PartialEq)]
pub struct BackendCall {
    pub call_id: String,
    pub channel_id: String,
    pub tool: String,
    pub arguments: Value,
    pub run_id: Option<String>,
    pub timeout: Duration,
}

/// Backend failure categories mapped to structured HTTP errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendError {
    /// Backend could not run at all (program missing, transport down).
    Unavailable(String),
    /// Backend executed the tool and reported a structured error.
    Rejected { code: &'static str, message: String },
    /// Backend call exceeded its timeout.
    Timeout,
    /// Malformed protocol, oversized output or unexpected failure.
    Failed(String),
    /// Backend is not configured (hub may queue instead).
    NotConfigured,
}

/// Pluggable channel execution backend (fake in tests, stdio CLI boundary in production).
pub trait ChannelBackend: Send + Sync {
    fn invoke(&self, call: &BackendCall) -> Result<Value, BackendError>;
}

/// Explicitly unavailable backend: never reports a fake success.
#[derive(Debug, Default, Clone, Copy)]
pub struct UnavailableBackend;

impl ChannelBackend for UnavailableBackend {
    fn invoke(&self, _call: &BackendCall) -> Result<Value, BackendError> {
        Err(BackendError::Unavailable(
            "no channel backend is wired in this build".into(),
        ))
    }
}

pub fn sanitize_backend_message(message: &str) -> String {
    let cleaned: String = message
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect();
    if cleaned.trim().is_empty() {
        "channel backend failed".into()
    } else {
        cleaned
    }
}
