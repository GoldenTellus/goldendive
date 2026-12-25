//! Server-Sent Events framing for MCP Streamable HTTP (`GET /mcp`).
//!
//! Frames follow the WHATWG event-stream format: optional `id:`, `event:` and
//! `retry:` fields, one `data:` line per source line, and a blank line to
//! dispatch. Server keep-alive comments are written as `: keep-alive`.
use std::fmt;

pub const DEFAULT_EVENT_TYPE: &str = "message";
pub const KEEP_ALIVE_FRAME: &str = ": keep-alive\n\n";
/// Maximum encoded size of one SSE event (data + fields).
pub const MAX_SSE_EVENT_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SseError {
    InvalidId,
    InvalidEvent,
    TooLarge,
}

impl fmt::Display for SseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidId => write!(f, "SSE id contains forbidden characters"),
            Self::InvalidEvent => write!(f, "SSE event name contains forbidden characters"),
            Self::TooLarge => write!(f, "SSE event exceeds {MAX_SSE_EVENT_BYTES} bytes"),
        }
    }
}

impl std::error::Error for SseError {}

/// One dispatched Server-Sent Event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent {
    pub id: Option<String>,
    pub event: String,
    pub data: String,
    pub retry: Option<u64>,
}

impl SseEvent {
    /// Build a `message` event carrying a JSON-RPC payload.
    pub fn message(id: Option<u64>, data: impl Into<String>) -> Self {
        Self {
            id: id.map(|n| n.to_string()),
            event: DEFAULT_EVENT_TYPE.to_string(),
            data: data.into(),
            retry: None,
        }
    }

    pub fn with_event(mut self, event: impl Into<String>) -> Self {
        self.event = event.into();
        self
    }

    pub fn with_retry(mut self, retry_ms: u64) -> Self {
        self.retry = Some(retry_ms);
        self
    }

    /// Validate field values before framing (defends against header injection).
    pub fn validate(&self) -> Result<(), SseError> {
        if let Some(id) = &self.id {
            if id.bytes().any(|b| matches!(b, b'\r' | b'\n' | 0)) {
                return Err(SseError::InvalidId);
            }
        }
        if self.event.is_empty() || self.event.bytes().any(|b| matches!(b, b'\r' | b'\n' | 0)) {
            return Err(SseError::InvalidEvent);
        }
        if self.data.len() > MAX_SSE_EVENT_BYTES || self.event.len() > MAX_SSE_EVENT_BYTES {
            return Err(SseError::TooLarge);
        }
        Ok(())
    }

    /// Encode this event as one SSE frame terminated by a blank line.
    pub fn encode(&self) -> Result<String, SseError> {
        self.validate()?;
        let mut out = String::new();
        if let Some(id) = &self.id {
            out.push_str("id: ");
            out.push_str(id);
            out.push('\n');
        }
        out.push_str("event: ");
        out.push_str(&self.event);
        out.push('\n');
        if let Some(retry) = self.retry {
            out.push_str(&format!("retry: {retry}\n"));
        }
        for line in self.data.split('\n') {
            out.push_str("data: ");
            out.push_str(line);
            out.push('\n');
        }
        out.push('\n');
        if out.len() > MAX_SSE_EVENT_BYTES {
            return Err(SseError::TooLarge);
        }
        Ok(out)
    }
}

/// Encode one event, returning a protocol error string instead of silently clipping.
pub fn encode_event(event: &SseEvent) -> Result<Vec<u8>, SseError> {
    event.encode().map(String::into_bytes)
}

/// A comment frame (ignored by clients, useful for keep-alive).
pub fn comment_frame(text: &str) -> String {
    let clean: String = text
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n' | '\0'))
        .take(256)
        .collect();
    format!(": {clean}\n\n")
}

/// Parse the `Last-Event-ID` header used for SSE reconnect replay.
pub fn parse_last_event_id(value: Option<&str>) -> Option<u64> {
    value?.trim().parse::<u64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_id_event_multiline_data_and_retry() {
        let event = SseEvent::message(Some(7), "{\"a\":1}\nsecond")
            .with_event("message")
            .with_retry(1500);
        let frame = event.encode().unwrap();
        assert_eq!(
            frame,
            "id: 7\nevent: message\nretry: 1500\ndata: {\"a\":1}\ndata: second\n\n"
        );
    }

    #[test]
    fn rejects_injection_and_oversized_fields() {
        let bad_id = SseEvent {
            id: Some("1\r\nX: y".into()),
            event: "message".into(),
            data: "{}".into(),
            retry: None,
        };
        assert_eq!(bad_id.encode().unwrap_err(), SseError::InvalidId);
        let bad_event = SseEvent {
            id: None,
            event: "bad\nevent".into(),
            data: "{}".into(),
            retry: None,
        };
        assert_eq!(bad_event.encode().unwrap_err(), SseError::InvalidEvent);
        let huge = SseEvent::message(None, "x".repeat(MAX_SSE_EVENT_BYTES + 1));
        assert_eq!(huge.encode().unwrap_err(), SseError::TooLarge);
    }

    #[test]
    fn comments_are_sanitized_and_keepalive_is_constant() {
        assert_eq!(comment_frame("ok\r\ninject"), ": okinject\n\n");
        assert_eq!(KEEP_ALIVE_FRAME, ": keep-alive\n\n");
        assert_eq!(parse_last_event_id(Some(" 42 ")), Some(42));
        assert_eq!(parse_last_event_id(Some("nope")), None);
        assert_eq!(parse_last_event_id(None), None);
    }
}
