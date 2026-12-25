//! Model provider contracts: stream guard, failure classification, reasoning/speed,
//! incremental SSE/HTTP response parsers, real HTTP/SSE/WS transport and BYOK clients.
#![forbid(unsafe_code)]

pub mod cancel;
pub mod chat;
pub mod egress;
pub mod failure;
pub mod guard;
pub mod http;
mod http_chunk;
mod http_error;
mod http_head;
pub mod provider;
pub mod providers;
pub mod retry;
pub mod secret;
pub mod sse;
pub mod transport;
mod transport_config;
mod transport_error;
mod transport_stream;
mod transport_ws;

pub use cancel::CancelToken;
pub use chat::{
    ChatAccumulator, ChatRequest, ChatResponse, ChatStreamEvent, Message, Role, StopReason,
    ToolCall, ToolDefinition, Usage,
};
pub use egress::{EgressError, EgressPolicy};
pub use failure::{classify_message, classify_status, FailureKind};
pub use guard::{Delta, GuardEvent, StreamGuard};
pub use http::{
    BodyFraming, ChunkedDecoder, ChunkedOutput, HeadParser, HttpError, HttpLimits, HttpVersion,
    ResponseHead,
};
pub use provider::{provider_event_from_sse, FakeProvider, ProviderEvent, ReasoningLevel, Speed};
pub use providers::{ProviderClient, ProviderEndpoint, ProviderKind, ProviderOptions};
pub use retry::RetryPolicy;
pub use secret::{EnvSecrets, SecretSource, SecretString, REDACTED};
pub use sse::{SseError, SseEvent, SseLimits, SseParser};
pub use transport::{
    HttpClientConfig, HttpProviderClient, StreamControl, TransportError, DEFAULT_TIMEOUT,
};
