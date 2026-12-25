//! Structured browser-control errors shared by policy, CDP discovery and actions.
use std::fmt;

/// Maximum characters kept in a browser error message (never includes typed
/// text, cookies or credentials; callers must also avoid logging secrets).
pub const MAX_ERROR_MESSAGE_CHARS: usize = 512;

/// Stable error code + sanitized human message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserError {
    pub code: &'static str,
    pub message: String,
}

impl BrowserError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        let raw: String = message.into();
        let message: String = raw
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_ERROR_MESSAGE_CHARS)
            .collect();
        Self { code, message }
    }

    pub fn code(&self) -> &'static str {
        self.code
    }
}

impl fmt::Display for BrowserError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for BrowserError {}
