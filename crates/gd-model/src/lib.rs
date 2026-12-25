//! Model provider contracts: stream guard, failure classification, reasoning/speed,
//! incremental SSE/HTTP response parsers and fake provider.
#![forbid(unsafe_code)]

pub mod failure;
pub mod guard;
pub mod http;
mod http_chunk;
mod http_error;
mod http_head;
pub mod provider;
pub mod sse;
pub mod transport;

pub use failure::{classify_message, classify_status, FailureKind};
pub use guard::{Delta, GuardEvent, StreamGuard};
pub use http::{
    BodyFraming, ChunkedDecoder, ChunkedOutput, HeadParser, HttpError, HttpLimits, HttpVersion,
    ResponseHead,
};
pub use provider::{provider_event_from_sse, FakeProvider, ProviderEvent, ReasoningLevel, Speed};
pub use sse::{SseError, SseEvent, SseLimits, SseParser};
