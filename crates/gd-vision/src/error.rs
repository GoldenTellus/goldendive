//! Structured vision provider errors without secrets or raw payloads.

use std::fmt;

/// Error returned by a [`crate::VisionProvider`].
///
/// `code` is a stable, machine-readable identifier and `message` is a bounded,
/// sanitized human-readable explanation. Neither field ever contains API keys,
/// image bytes or raw provider payloads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisionError {
    pub code: &'static str,
    pub message: String,
}

impl VisionError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn code(&self) -> &'static str {
        self.code
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for VisionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for VisionError {}

/// Truncate on a character boundary to at most `max_chars` characters.
pub(crate) fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    if max_chars <= 3 {
        return text.chars().take(max_chars).collect();
    }
    let mut out: String = text.chars().take(max_chars - 3).collect();
    out.push_str("...");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_and_truncation_are_bounded() {
        let err = VisionError::new("bad", "things went wrong");
        assert_eq!(err.code(), "bad");
        assert_eq!(err.message(), "things went wrong");
        assert_eq!(err.to_string(), "bad: things went wrong");
        assert_eq!(truncate_chars("abcdef", 10), "abcdef");
        assert_eq!(truncate_chars("abcdef", 6), "abcdef");
        assert_eq!(truncate_chars("abcdef", 5), "ab...");
        assert_eq!(truncate_chars("你好世界", 2), "你好");
    }
}
