//! BYOK direct provider clients: OpenAI-compatible, Qwen/DashScope, Anthropic, Gemini.

mod anthropic;
mod anthropic_response;
mod anthropic_stream;
mod client;
mod client_util;
mod decoder;
mod endpoint;
mod gemini;
mod gemini_response;
mod gemini_stream;
mod openai;
mod openai_response;
mod openai_stream;
mod util;

pub use client::ProviderClient;
pub use endpoint::{ProviderEndpoint, ProviderKind, ProviderOptions};
