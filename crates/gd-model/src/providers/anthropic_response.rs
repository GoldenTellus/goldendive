use serde_json::Value;

use crate::chat::{ChatResponse, StopReason, ToolCall, Usage};
use crate::transport::TransportError;

use super::util::{provider_error_message, value_to_arguments};

pub(crate) fn decode_response(value: &Value) -> Result<ChatResponse, TransportError> {
    if value.get("error").is_some() || value.get("type").and_then(Value::as_str) == Some("error") {
        let message = provider_error_message(value).unwrap_or_else(|| "provider error".to_string());
        return Err(TransportError::Stream(message));
    }
    let blocks = value
        .get("content")
        .and_then(Value::as_array)
        .ok_or_else(|| TransportError::InvalidResponse("missing content".into()))?;
    let mut text = String::new();
    let mut tool_calls = Vec::new();
    let mut tool_index = 0usize;
    for block in blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => {
                if let Some(chunk) = block.get("text").and_then(Value::as_str) {
                    text.push_str(chunk);
                }
            }
            Some("tool_use") => {
                tool_index += 1;
                let id = block
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("call_{tool_index}"));
                let name = block
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let arguments = value_to_arguments(block.get("input"));
                tool_calls.push(ToolCall {
                    id,
                    name,
                    arguments,
                });
            }
            _ => {}
        }
    }
    let stop_reason = value
        .get("stop_reason")
        .and_then(Value::as_str)
        .and_then(stop_reason_from);
    let usage = value.get("usage").and_then(|usage| {
        Usage::from_parts(
            usage.get("input_tokens").and_then(Value::as_u64),
            usage.get("output_tokens").and_then(Value::as_u64),
            None,
        )
    });
    Ok(ChatResponse {
        text,
        tool_calls,
        usage,
        stop_reason,
    })
}

pub(crate) fn stop_reason_from(raw: &str) -> Option<StopReason> {
    let reason = match raw {
        "end_turn" => StopReason::EndTurn,
        "max_tokens" => StopReason::MaxTokens,
        "stop_sequence" => StopReason::StopSequence,
        "tool_use" => StopReason::ToolUse,
        "refusal" => StopReason::ContentFilter,
        other => StopReason::Other(other.to_string()),
    };
    Some(reason)
}
