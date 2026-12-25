//! Normalized chat request/response types shared by provider wire codecs.

mod accumulator;
mod events;
mod types;

pub use accumulator::ChatAccumulator;
pub use events::{ChatResponse, ChatStreamEvent, StopReason, Usage};
pub use types::{ChatRequest, Message, Role, ToolCall, ToolDefinition};
