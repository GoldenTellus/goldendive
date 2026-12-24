//! macOS native helper JSONL client (request id matching, auth token, fake transport).
#![forbid(unsafe_code)]

pub mod client;
pub mod transport;

pub use client::MacosHelperClient;
pub use transport::HelperTransport;
