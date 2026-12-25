use serde_json::Value;

use crate::chat::{ChatResponse, StopReason, ToolCall, Usage};
use crate::transport::TransportError;

use super::util::{content_text, provider_error_message, value_to_arguments};

pub(crate) fn decode_response(value: &Value) -> Result<ChatResponse, TransportError> {
    if value.get("error").is_some() {
        let message = provider_error_message(value).unwrap_or_else(|| "provider error".to_string());
        return Err(TransportError::Stream(message));
    }
    let choice = value
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .ok_or_else(|| TransportError::InvalidResponse("missing choices".into()))?;
    let message = choice.get("message").cloned().unwrap_or(Value::Null);
    let text = content_text(message.get("content").unwrap_or(&Value::Null));
    let tool_calls = parse_tool_calls(message.get("tool_calls"));
    let stop_reason = choice
        .get("finish_reason")
        .and_then(Value::as_str)
        .and_then(stop_reason_from);
    let usage = parse_usage(value.get("usage"));
    Ok(ChatResponse {
        text,
        tool_calls,
        usage,
        stop_reason,
    })
}

fn parse_tool_calls(value: Option<&Value>) -> Vec<ToolCall> {
    value
        .and_then(Value::as_array)
        .map(|calls| {
            calls
                .iter()
                .enumerate()
                .map(|(index, call)| {
                    let function = call.get("function").cloned().unwrap_or(Value::Null);
                    let id = call
                        .get("id")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .unwrap_or_else(|| format!("call_{}", index + 1));
                    let name = function
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let arguments = value_to_arguments(function.get("arguments"));
                    ToolCall {
                        id,
                        name,
                        arguments,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn parse_usage(value: Option<&Value>) -> Option<Usage> {
    let usage = value?;
    Usage::from_parts(
        usage.get("prompt_tokens").and_then(Value::as_u64),
        usage.get("completion_tokens").and_then(Value::as_u64),
        usage.get("total_tokens").and_then(Value::as_u64),
    )
}

pub(crate) fn stop_reason_from(raw: &str) -> Option<StopReason> {
    let reason = match raw {
        "stop" => StopReason::EndTurn,
        "length" => StopReason::MaxTokens,
        "tool_calls" | "function_call" => StopReason::ToolUse,
        "content_filter" => StopReason::ContentFilter,
        "stop_sequence" => StopReason::StopSequence,
        other => StopReason::Other(other.to_string()),
    };
    Some(reason)
}
