//! Local trace events, redaction and in-memory/JSONL sink.
#![forbid(unsafe_code)]

pub mod trace;

pub use trace::{redact_value, TraceEvent, TraceSink, TraceStore};
