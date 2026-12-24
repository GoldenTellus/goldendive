//! gd-ref.v1 JSONL reference sidecar protocol (dev-only; see docs/adr/0007-reference-sidecar.md).
#![forbid(unsafe_code)]

pub mod ops;
pub mod protocol;

pub use protocol::{
    event_line, parse_request_bytes, parse_request_line, response_error, response_ok, Event, Hello,
    RefError, Request, Response, CONTRACT,
};
