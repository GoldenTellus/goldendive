//! Local trace events, redaction and in-memory/JSONL sink.
#![forbid(unsafe_code)]

pub mod file;
pub mod trace;

pub use file::{read_redacted_events, FileTraceSink};
pub use trace::{redact_value, TraceEvent, TraceSink, TraceStore};
