use crate::provider::ProviderEvent;

use super::types::ToolCall;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
}

impl Usage {
    pub fn new(input_tokens: u64, output_tokens: u64) -> Self {
        Self {
            input_tokens,
            output_tokens,
            total_tokens: input_tokens.saturating_add(output_tokens),
        }
    }

    pub fn from_parts(input: Option<u64>, output: Option<u64>, total: Option<u64>) -> Option<Self> {
        if input.is_none() && output.is_none() && total.is_none() {
            return None;
        }
        let input_tokens = input.unwrap_or(0);
        let output_tokens = output.unwrap_or(0);
        let total_tokens = total.unwrap_or_else(|| input_tokens.saturating_add(output_tokens));
        Some(Self {
            input_tokens,
            output_tokens,
            total_tokens,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    EndTurn,
    MaxTokens,
    StopSequence,
    ToolUse,
    ContentFilter,
    Other(String),
}

impl StopReason {
    pub fn as_str(&self) -> &str {
        match self {
            Self::EndTurn => "end_turn",
            Self::MaxTokens => "max_tokens",
            Self::StopSequence => "stop_sequence",
            Self::ToolUse => "tool_use",
            Self::ContentFilter => "content_filter",
            Self::Other(other) => other,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChatResponse {
    pub text: String,
    pub tool_calls: Vec<ToolCall>,
    pub usage: Option<Usage>,
    pub stop_reason: Option<StopReason>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatStreamEvent {
    Delta(String),
    ToolCallDelta {
        index: usize,
        id: Option<String>,
        name: Option<String>,
        arguments_delta: String,
    },
    Usage(Usage),
    Done(Option<StopReason>),
    Error(String),
}

impl ChatStreamEvent {
    /// Project normalized events onto the legacy `ProviderEvent` stream shape.
    pub fn to_provider_event(&self) -> Option<ProviderEvent> {
        match self {
            Self::Delta(text) => Some(ProviderEvent::Delta(text.clone())),
            Self::Done(_) => Some(ProviderEvent::Done),
            Self::Error(message) => Some(ProviderEvent::Error(message.clone())),
            Self::ToolCallDelta { .. } | Self::Usage(_) => None,
        }
    }
}
