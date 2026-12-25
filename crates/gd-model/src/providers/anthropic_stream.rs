use serde_json::Value;

use crate::chat::{ChatStreamEvent, StopReason, Usage};
use crate::sse::SseEvent;
use crate::transport::StreamControl;

use super::anthropic_response::stop_reason_from;
use super::util::{provider_error_message, value_to_arguments};

#[derive(Debug, Default)]
pub(crate) struct StreamState {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    usage_emitted: bool,
    stop_reason: Option<StopReason>,
}

impl StreamState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stop_reason(&self) -> Option<StopReason> {
        self.stop_reason.clone()
    }

    pub fn finish_usage(&mut self) -> Option<Usage> {
        if self.usage_emitted {
            return None;
        }
        let usage = Usage::from_parts(self.input_tokens, self.output_tokens, None)?;
        self.usage_emitted = true;
        Some(usage)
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
            serde_json::from_str(data).map_err(|_| "invalid Anthropic SSE JSON".to_string())?;
        if value.get("type").and_then(Value::as_str) == Some("error")
            || value.get("error").is_some()
        {
            let message = provider_error_message(&value)
                .unwrap_or_else(|| "provider stream error".to_string());
            return Err(message);
        }
        let kind = if event.event == "message" {
            value
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("message")
        } else {
            event.event.as_str()
        };
        let mut events = Vec::new();
        let mut control = StreamControl::Continue;
        match kind {
            "message_start" => {
                if let Some(usage) = value.get("message").and_then(|m| m.get("usage")) {
                    self.input_tokens = usage.get("input_tokens").and_then(Value::as_u64);
                    if let Some(output) = usage.get("output_tokens").and_then(Value::as_u64) {
                        self.output_tokens = Some(output);
                    }
                }
            }
            "content_block_start" => {
                let index = content_index(&value);
                let block = value.get("content_block").cloned().unwrap_or(Value::Null);
                match block.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        if let Some(text) = block.get("text").and_then(Value::as_str) {
                            if !text.is_empty() {
                                events.push(ChatStreamEvent::Delta(text.to_string()));
                            }
                        }
                    }
                    Some("tool_use") => {
                        let id = block.get("id").and_then(Value::as_str).map(str::to_string);
                        let name = block
                            .get("name")
                            .and_then(Value::as_str)
                            .map(str::to_string);
                        let initial = block.get("input").filter(|input| {
                            input.as_object().is_some_and(|object| !object.is_empty())
                        });
                        events.push(ChatStreamEvent::ToolCallDelta {
                            index,
                            id,
                            name,
                            arguments_delta: initial
                                .map(|input| value_to_arguments(Some(input)))
                                .unwrap_or_default(),
                        });
                    }
                    _ => {}
                }
            }
            "content_block_delta" => {
                let index = content_index(&value);
                let delta = value.get("delta").cloned().unwrap_or(Value::Null);
                match delta.get("type").and_then(Value::as_str) {
                    Some("text_delta") => {
                        if let Some(text) = delta.get("text").and_then(Value::as_str) {
                            if !text.is_empty() {
                                events.push(ChatStreamEvent::Delta(text.to_string()));
                            }
                        }
                    }
                    Some("input_json_delta") => {
                        if let Some(partial) = delta.get("partial_json").and_then(Value::as_str) {
                            if !partial.is_empty() {
                                events.push(ChatStreamEvent::ToolCallDelta {
                                    index,
                                    id: None,
                                    name: None,
                                    arguments_delta: partial.to_string(),
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
            "message_delta" => {
                if let Some(reason) = value
                    .get("delta")
                    .and_then(|delta| delta.get("stop_reason"))
                    .and_then(Value::as_str)
                {
                    self.stop_reason = stop_reason_from(reason);
                }
                if let Some(usage) = value.get("usage") {
                    if let Some(input) = usage.get("input_tokens").and_then(Value::as_u64) {
                        self.input_tokens = Some(input);
                    }
                    if let Some(output) = usage.get("output_tokens").and_then(Value::as_u64) {
                        self.output_tokens = Some(output);
                    }
                    if let Some(combined) =
                        Usage::from_parts(self.input_tokens, self.output_tokens, None)
                    {
                        self.usage_emitted = true;
                        events.push(ChatStreamEvent::Usage(combined));
                    }
                }
            }
            "message_stop" => control = StreamControl::Stop,
            _ => {}
        }
        Ok((events, control))
    }
}

fn content_index(value: &Value) -> usize {
    value
        .get("index")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0)
}
