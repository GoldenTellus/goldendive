//! Vision grounding parsing, coordinate conversion, token metering and
//! real vision grounding providers (OpenAI-compatible and Anthropic).
#![forbid(unsafe_code)]

mod anthropic;
mod base64;
mod endpoint;
mod error;
mod fallback;
mod http;
mod image;
mod openai;
mod provider;

pub mod grounding;
pub mod meter;

pub use anthropic::{
    parse_anthropic_text, AnthropicVision, DEFAULT_ANTHROPIC_ENDPOINT, DEFAULT_ANTHROPIC_VERSION,
};
pub use base64::base64_encode;
pub use error::VisionError;
pub use fallback::FallbackVision;
pub use grounding::{
    image_size, parse_pair, parse_pairs, parse_yes, to_pixels, Convention, ImageSize, PixelPoint,
};
pub use image::detect_image_mime;
pub use meter::TokenMeter;
pub use openai::{parse_openai_text, OpenAiCompatibleVision};
pub use provider::{
    AskOptions, VisionProvider, DEFAULT_MAX_RESPONSE_BYTES, DEFAULT_MAX_TOKENS, DEFAULT_TIMEOUT_MS,
    MAX_IMAGE_BYTES, MAX_MAX_TOKENS, MAX_PROMPT_CHARS,
};
