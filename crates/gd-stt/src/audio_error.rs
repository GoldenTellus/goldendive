//! Structured helper/audio errors shared by capture, playback and TTS adapters.
//!
//! Helper error replies and transport failures are mapped to explicit variants
//! (permission, auth, timeout, unavailable, protocol, payload bounds). Messages
//! are sanitized and bounded; audio payloads, spoken text and auth tokens are
//! never included or logged.

use std::fmt;

/// Maximum retained helper error message length (characters).
pub const MAX_AUDIO_ERROR_CHARS: usize = 256;

/// Sanitize a helper/transport message: strip control characters and bound length.
pub(crate) fn sanitize_message(message: &str) -> String {
    let cleaned: String = message
        .chars()
        .filter(|character| !character.is_control())
        .take(MAX_AUDIO_ERROR_CHARS)
        .collect();
    if cleaned.is_empty() {
        "helper request failed".into()
    } else {
        cleaned
    }
}

/// Structured error from a helper-backed audio capture/playback/TTS operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioError {
    PermissionDenied,
    ScreenLocked,
    AuthFailed,
    Timeout,
    Unavailable(String),
    Denied,
    Busy,
    InvalidArgs(String),
    Unsupported(String),
    PayloadTooLarge { bytes: usize, max: usize },
    Protocol(String),
    Helper { code: String, message: String },
}

impl AudioError {
    /// Transport-level unavailability/timeouts are safe to retry or fall back from.
    pub fn is_unavailable(&self) -> bool {
        matches!(self, Self::Unavailable(_) | Self::Timeout)
    }

    pub(crate) fn from_platform(error: &gd_macos_client::PlatformError) -> Self {
        match error {
            gd_macos_client::PlatformError::Io(message) => {
                Self::Unavailable(sanitize_message(message))
            }
            gd_macos_client::PlatformError::Protocol(message) => {
                Self::Protocol(sanitize_message(message))
            }
            gd_macos_client::PlatformError::Auth(_) => Self::AuthFailed,
            gd_macos_client::PlatformError::Timeout => Self::Timeout,
        }
    }

    pub(crate) fn from_helper_reply(code: Option<&str>, error: Option<&str>) -> Self {
        let code = code.unwrap_or("failed");
        let message = error.unwrap_or(code);
        match code {
            "auth_failed" => Self::AuthFailed,
            "permission" => Self::PermissionDenied,
            "screen_locked" => Self::ScreenLocked,
            "timeout" => Self::Timeout,
            "denied" => Self::Denied,
            "busy" => Self::Busy,
            "invalid_args" => Self::InvalidArgs(sanitize_message(message)),
            "unsupported" | "unimplemented" => Self::Unsupported(sanitize_message(message)),
            other => Self::Helper {
                code: sanitize_message(other).chars().take(64).collect(),
                message: sanitize_message(message),
            },
        }
    }
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PermissionDenied => write!(f, "audio permission denied"),
            Self::ScreenLocked => write!(f, "screen is locked"),
            Self::AuthFailed => write!(f, "helper authentication failed"),
            Self::Timeout => write!(f, "helper request timed out"),
            Self::Unavailable(message) => write!(f, "audio backend unavailable: {message}"),
            Self::Denied => write!(f, "audio request denied"),
            Self::Busy => write!(f, "audio backend busy"),
            Self::InvalidArgs(message) => write!(f, "invalid audio arguments: {message}"),
            Self::Unsupported(message) => write!(f, "audio unsupported: {message}"),
            Self::PayloadTooLarge { bytes, max } => {
                write!(f, "audio payload too large: {bytes} bytes (max {max})")
            }
            Self::Protocol(message) => write!(f, "audio protocol error: {message}"),
            Self::Helper { code, message } => {
                write!(f, "audio helper error ({code}): {message}")
            }
        }
    }
}

impl std::error::Error for AudioError {}
