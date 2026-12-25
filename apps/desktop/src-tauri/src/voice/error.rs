//! Structured voice errors surfaced by Tauri commands (never fake success).
//!
//! Status codes mirror the desktop contract: 400 invalid args, 409 conflicts,
//! 503 helper/STT/provider unavailable and 500 internal errors. Messages never
//! contain API keys, helper tokens, PCM audio or raw request arguments.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::session::redact::Redactor;

const MAX_ERROR_CODE_CHARS: usize = 64;
const MAX_ERROR_MESSAGE_CHARS: usize = 512;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VoiceError {
    pub status: u16,
    pub code: String,
    pub message: String,
}

impl VoiceError {
    pub fn new(status: u16, code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            status,
            code: code.into(),
            message: message.into(),
        }
    }

    pub fn invalid_args(message: impl Into<String>) -> Self {
        Self::new(400, "invalid_args", message)
    }

    pub fn conflict(code: &str, message: impl Into<String>) -> Self {
        Self::new(409, code, message)
    }

    pub fn unavailable(code: &str, message: impl Into<String>) -> Self {
        Self::new(503, code, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(500, "internal_error", message)
    }

    /// Redact known secrets/credential shapes, strip control characters and bound
    /// both code and message before the error leaves the host.
    pub fn sanitized(&self, redactor: &Redactor) -> Self {
        Self {
            status: self.status,
            code: redactor.sanitize_bounded(&self.code, MAX_ERROR_CODE_CHARS),
            message: redactor.sanitize_bounded(&self.message, MAX_ERROR_MESSAGE_CHARS),
        }
    }
}

impl fmt::Display for VoiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for VoiceError {}
