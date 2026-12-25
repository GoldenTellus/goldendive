use serde_json::Value;

use crate::chat::{ChatStreamEvent, StopReason};
use crate::sse::SseEvent;
use crate::transport::StreamControl;

use super::openai_response::{parse_usage, stop_reason_from};
use super::util::{content_text, provider_error_message};

#[derive(Debug, Default)]
pub(crate) struct StreamState {
    stop_reason: Option<StopReason>,
}

impl StreamState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stop_reason(&self) -> Option<StopReason> {
        self.stop_reason.clone()
    }

    pub fn decode(
        &mut self,
        event: &SseEvent,
    ) -> Result<(Vec<ChatStreamEvent>, StreamControl), String> {
        let data = event.data.trim();
        if data.is_empty() {
            return Ok((Vec::new(), StreamControl::Continue));
        }
        if data == "[DONE]" {
            return Ok((Vec::new(), StreamControl::Stop));
        }
        let value: Value =
            serde_json::from_str(data).map_err(|_| "invalid OpenAI SSE JSON".to_string())?;
        if value.get("error").is_some() {
            let message = provider_error_message(&value)
                .unwrap_or_else(|| "provider stream error".to_string());
            return Err(message);
        }
        let mut events = Vec::new();
        if let Some(usage) = parse_usage(value.get("usage")) {
            events.push(ChatStreamEvent::Usage(usage));
        }
        if let Some(choice) = value
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|choices| choices.first())
        {
            let delta = choice
                .get("delta")
                .or_else(|| choice.get("message"))
                .cloned()
                .unwrap_or(Value::Null);
            let text = content_text(delta.get("content").unwrap_or(&Value::Null));
            if !text.is_empty() {
                events.push(ChatStreamEvent::Delta(text));
            }
            if let Some(calls) = delta.get("tool_calls").and_then(Value::as_array) {
                for (position, call) in calls.iter().enumerate() {
                    let index = call
                        .get("index")
                        .and_then(Value::as_u64)
                        .and_then(|n| usize::try_from(n).ok())
                        .unwrap_or(position);
                    let id = call.get("id").and_then(Value::as_str).map(str::to_string);
                    let function = call.get("function").cloned().unwrap_or(Value::Null);
                    let name = function
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    let arguments_delta = match function.get("arguments") {
                        None | Some(Value::Null) => String::new(),
                        Some(Value::String(raw)) => raw.clone(),
                        Some(other) => serde_json::to_string(other).unwrap_or_default(),
                    };
                    events.push(ChatStreamEvent::ToolCallDelta {
                        index,
                        id,
                        name,
                        arguments_delta,
                    });
                }
            }
            if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
                self.stop_reason = stop_reason_from(reason);
            }
        }
        Ok((events, StreamControl::Continue))
    }
}
