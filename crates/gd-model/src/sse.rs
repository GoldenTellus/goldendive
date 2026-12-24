//! Incremental Server-Sent Events parser for provider streams (WHATWG rules:
//! LF/CRLF/CR endings, event/data/id/retry fields, comments, multi-line data, bounded buffers).

use std::fmt;

/// Byte limits enforced while parsing an event stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SseLimits {
    pub max_line_bytes: usize,  // per line, excluding terminator
    pub max_event_bytes: usize, // per event across data/event/id fields
}

impl Default for SseLimits {
    fn default() -> Self {
        Self {
            max_line_bytes: 64 * 1024,
            max_event_bytes: 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SseError {
    LineTooLong { limit: usize },
    EventTooLong { limit: usize },
}

impl fmt::Display for SseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LineTooLong { limit } => write!(f, "SSE line exceeds {limit} bytes"),
            Self::EventTooLong { limit } => write!(f, "SSE event exceeds {limit} bytes"),
        }
    }
}

impl std::error::Error for SseError {}

/// A dispatched Server-Sent Event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent {
    pub event: String,      // event type, defaults to "message"
    pub data: String,       // data lines joined by LF
    pub id: Option<String>, // last event ID at dispatch time
}

/// Incremental SSE parser accepting arbitrary byte chunks.
#[derive(Debug, Clone, Default)]
pub struct SseParser {
    limits: SseLimits,
    line: Vec<u8>,
    pending_cr: bool,
    first_line: bool,
    event_type: String,
    data: String,
    event_bytes: usize,
    id_buffer: Option<String>,
    last_event_id: Option<String>,
    retry: Option<u64>,
}

impl SseParser {
    pub fn new(limits: SseLimits) -> Self {
        Self {
            limits,
            first_line: true,
            ..Self::default()
        }
    }

    /// Most recent `id:` value committed by a dispatch; latest `retry:` in ms.
    pub fn last_event_id(&self) -> Option<&str> {
        self.last_event_id.as_deref()
    }
    pub fn retry(&self) -> Option<u64> {
        self.retry
    }

    /// Feed a chunk of stream bytes, returning events dispatched by this chunk.
    pub fn feed(&mut self, bytes: &[u8]) -> Result<Vec<SseEvent>, SseError> {
        let mut events = Vec::new();
        for &b in bytes {
            if self.pending_cr {
                self.pending_cr = false;
                if b == b'\n' {
                    continue;
                }
            }
            match b {
                b'\r' => {
                    self.end_line(&mut events)?;
                    self.pending_cr = true;
                }
                b'\n' => self.end_line(&mut events)?,
                _ => {
                    let limit = self.limits.max_line_bytes;
                    if self.line.len() >= limit {
                        return Err(SseError::LineTooLong { limit });
                    }
                    self.line.push(b);
                }
            }
        }
        Ok(events)
    }

    /// Signal end of stream; an incomplete event is discarded per the SSE spec.
    pub fn flush(&mut self) -> Result<Vec<SseEvent>, SseError> {
        self.line.clear();
        self.pending_cr = false;
        self.event_type.clear();
        self.data.clear();
        self.event_bytes = 0;
        self.id_buffer = None;
        Ok(Vec::new())
    }
    fn end_line(&mut self, events: &mut Vec<SseEvent>) -> Result<(), SseError> {
        let mut line = std::mem::take(&mut self.line);
        if self.first_line {
            self.first_line = false;
            if line.starts_with(&[0xEF, 0xBB, 0xBF]) {
                line.drain(..3);
            }
        }
        let text = String::from_utf8_lossy(&line).into_owned();
        if text.is_empty() {
            self.dispatch(events);
            return Ok(());
        }
        if text.starts_with(':') {
            return Ok(());
        }
        let (field, value) = match text.split_once(':') {
            Some((field, value)) => (field, value.strip_prefix(' ').unwrap_or(value)),
            None => (text.as_str(), ""),
        };
        self.process_field(field, value)
    }
    fn process_field(&mut self, field: &str, value: &str) -> Result<(), SseError> {
        match field {
            "event" => {
                self.add_event_bytes(value.len())?;
                self.event_type.clear();
                self.event_type.push_str(value);
            }
            "data" => {
                self.add_event_bytes(value.len() + 1)?;
                self.data.push_str(value);
                self.data.push('\n');
            }
            "id" => {
                if !value.contains('\0') {
                    self.add_event_bytes(value.len())?;
                    self.id_buffer = Some(value.to_string());
                }
            }
            "retry" if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) => {
                if let Ok(ms) = value.parse::<u64>() {
                    self.retry = Some(ms);
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn add_event_bytes(&mut self, n: usize) -> Result<(), SseError> {
        let limit = self.limits.max_event_bytes;
        if self.event_bytes.saturating_add(n) > limit {
            return Err(SseError::EventTooLong { limit });
        }
        self.event_bytes += n;
        Ok(())
    }
    fn dispatch(&mut self, events: &mut Vec<SseEvent>) {
        if let Some(id) = self.id_buffer.clone() {
            self.last_event_id = Some(id);
        }
        let has_data = !self.data.is_empty();
        let mut data = std::mem::take(&mut self.data);
        if has_data {
            data.pop();
            let event = if self.event_type.is_empty() {
                "message".to_string()
            } else {
                std::mem::take(&mut self.event_type)
            };
            events.push(SseEvent {
                event,
                data,
                id: self.last_event_id.clone(),
            });
        }
        self.event_type.clear();
        self.event_bytes = 0;
    }
}
