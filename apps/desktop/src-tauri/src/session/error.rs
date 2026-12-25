//! Structured session errors surfaced by Tauri commands (never fake success).
//!
//! Status codes mirror the control-plane contract: 400 invalid args, 409
//! conflicts, 503 helper/planner unavailable and 500 internal errors.

use std::fmt;

use gd_mcp::{ControlError, ToolError};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SessionError {
    pub status: u16,
    pub code: String,
    pub message: String,
}

impl SessionError {
    pub fn new(status: u16, code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            status,
            code: code.into(),
            message: message.into(),
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(400, "invalid_args", message)
    }

    pub fn conflict(code: &str, message: impl Into<String>) -> Self {
        Self::new(409, code, message)
    }

    pub fn unavailable(code: &str, message: impl Into<String>) -> Self {
        Self::new(503, code, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(404, "task_not_found", message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(500, "internal_error", message)
    }

    pub fn from_control(error: ControlError) -> Self {
        Self::new(error.status, error.code, error.message)
    }

    pub fn from_tool(error: ToolError) -> Self {
        let message = error.message;
        match error.code {
            "capability_unavailable"
            | "helper_io"
            | "helper_timeout"
            | "helper_auth_failed"
            | "helper_protocol"
            | "helper_redial"
            | "helper_denied"
            | "helper_busy"
            | "helper_stale"
            | "helper_failed"
            | "helper_error" => Self::new(503, error.code, message),
            "invalid_args" => Self::new(400, error.code, message),
            other => Self::new(500, other, message),
        }
    }

    /// Whether this error came from a missing/unavailable helper or planner.
    pub fn is_unavailable(&self) -> bool {
        self.status == 503
    }
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for SessionError {}
