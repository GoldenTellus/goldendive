use serde_json::Value;

use crate::chat::{ChatStreamEvent, StopReason, Usage};
use crate::sse::SseEvent;
use crate::transport::StreamControl;

use super::gemini_response::{parse_usage, stop_reason_from};
use super::util::{provider_error_message, value_to_arguments};

#[derive(Debug, Default)]
pub(crate) struct StreamState {
    stop_reason: Option<StopReason>,
    next_call: usize,
    saw_tool_call: bool,
    last_usage: Option<Usage>,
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
            serde_json::from_str(data).map_err(|_| "invalid Gemini SSE JSON".to_string())?;
        let mut events = Vec::new();
        let mut stop = false;
        if let Some(chunks) = value.as_array() {
            for chunk in chunks {
                if self.process_chunk(chunk, &mut events)? {
                    stop = true;
                }
            }
        } else if self.process_chunk(&value, &mut events)? {
            stop = true;
        }
        Ok((
            events,
            if stop {
                StreamControl::Stop
            } else {
                StreamControl::Continue
            },
        ))
    }

    fn process_chunk(
        &mut self,
        value: &Value,
        events: &mut Vec<ChatStreamEvent>,
    ) -> Result<bool, String> {
        if value.get("error").is_some() {
            let message = provider_error_message(value)
                .unwrap_or_else(|| "provider stream error".to_string());
            return Err(message);
        }
        if let Some(usage) = parse_usage(value.get("usageMetadata")) {
            if self.last_usage.as_ref() != Some(&usage) {
                self.last_usage = Some(usage);
                events.push(ChatStreamEvent::Usage(usage));
            }
        }
        if let Some(candidate) = value
            .get("candidates")
            .and_then(Value::as_array)
            .and_then(|candidates| candidates.first())
        {
            self.collect_candidate(candidate, events);
            if let Some(reason) = candidate
                .get("finishReason")
                .or_else(|| candidate.get("finish_reason"))
                .and_then(Value::as_str)
            {
                let has_tools = self.saw_tool_call;
                self.stop_reason = stop_reason_from(reason, has_tools);
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn collect_candidate(&mut self, candidate: &Value, events: &mut Vec<ChatStreamEvent>) {
        let Some(parts) = candidate
            .get("content")
            .and_then(|content| content.get("parts"))
            .and_then(Value::as_array)
        else {
            return;
        };
        for part in parts {
            if part.get("thought").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            if let Some(text) = part.get("text").and_then(Value::as_str) {
                if !text.is_empty() {
                    events.push(ChatStreamEvent::Delta(text.to_string()));
                }
            }
            if let Some(call) = part.get("functionCall") {
                let index = self.next_call;
                self.next_call += 1;
                self.saw_tool_call = true;
                let id = call
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("call_{}", index + 1));
                let name = call.get("name").and_then(Value::as_str).map(str::to_string);
                let arguments_delta = value_to_arguments(call.get("args"));
                events.push(ChatStreamEvent::ToolCallDelta {
                    index,
                    id: Some(id),
                    name,
                    arguments_delta,
                });
            }
        }
    }
}
