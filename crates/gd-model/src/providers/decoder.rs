use crate::chat::{ChatStreamEvent, StopReason, Usage};
use crate::sse::SseEvent;
use crate::transport::StreamControl;

use super::endpoint::ProviderKind;
use super::util::error_message_from_sse_data;
use super::{anthropic, gemini, openai};

pub(crate) enum Decoder {
    OpenAi(openai::StreamState),
    Anthropic(anthropic::StreamState),
    Gemini(gemini::StreamState),
}

impl Decoder {
    pub fn new(kind: ProviderKind) -> Self {
        match kind {
            ProviderKind::OpenAi | ProviderKind::OpenAiCompatible | ProviderKind::Qwen => {
                Self::OpenAi(openai::StreamState::new())
            }
            ProviderKind::Anthropic => Self::Anthropic(anthropic::StreamState::new()),
            ProviderKind::Gemini => Self::Gemini(gemini::StreamState::new()),
        }
    }

    pub fn decode(
        &mut self,
        event: &SseEvent,
    ) -> Result<(Vec<ChatStreamEvent>, StreamControl), String> {
        if event.event == "error" {
            let message = error_message_from_sse_data(&event.data)
                .unwrap_or_else(|| "provider stream error".to_string());
            return Err(message);
        }
        match self {
            Self::OpenAi(state) => state.decode(event),
            Self::Anthropic(state) => state.decode(event),
            Self::Gemini(state) => state.decode(event),
        }
    }

    pub fn stop_reason(&self) -> Option<StopReason> {
        match self {
            Self::OpenAi(state) => state.stop_reason(),
            Self::Anthropic(state) => state.stop_reason(),
            Self::Gemini(state) => state.stop_reason(),
        }
    }

    pub fn finish_usage(&mut self) -> Option<Usage> {
        match self {
            Self::OpenAi(_) | Self::Gemini(_) => None,
            Self::Anthropic(state) => state.finish_usage(),
        }
    }
}
