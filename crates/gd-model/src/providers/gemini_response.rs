use serde_json::Value;

use crate::chat::{ChatResponse, StopReason, ToolCall, Usage};
use crate::transport::TransportError;

use super::util::{provider_error_message, value_to_arguments};

pub(crate) fn decode_response(value: &Value) -> Result<ChatResponse, TransportError> {
    if value.get("error").is_some() {
        let message = provider_error_message(value).unwrap_or_else(|| "provider error".to_string());
        return Err(TransportError::Stream(message));
    }
    let mut text = String::new();
    let mut tool_calls = Vec::new();
    let mut stop_reason = None;
    if let Some(candidate) = value
        .get("candidates")
        .and_then(Value::as_array)
        .and_then(|candidates| candidates.first())
    {
        collect_parts(
            candidate
                .get("content")
                .and_then(|content| content.get("parts")),
            &mut text,
            &mut tool_calls,
        );
        if let Some(reason) = candidate
            .get("finish_reason")
            .or_else(|| candidate.get("finishReason"))
            .and_then(Value::as_str)
        {
            stop_reason = stop_reason_from(reason, !tool_calls.is_empty());
        }
    } else if let Some(reason) = value
        .get("promptFeedback")
        .and_then(|feedback| feedback.get("blockReason"))
        .and_then(Value::as_str)
    {
        stop_reason = stop_reason_from(reason, false);
    } else {
        return Err(TransportError::InvalidResponse("missing candidates".into()));
    }
    let usage = parse_usage(value.get("usageMetadata"));
    Ok(ChatResponse {
        text,
        tool_calls,
        usage,
        stop_reason,
    })
}

fn collect_parts(parts: Option<&Value>, text: &mut String, tool_calls: &mut Vec<ToolCall>) {
    let Some(parts) = parts.and_then(Value::as_array) else {
        return;
    };
    for part in parts {
        if part.get("thought").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        if let Some(chunk) = part.get("text").and_then(Value::as_str) {
            text.push_str(chunk);
        }
        if let Some(call) = part.get("functionCall") {
            let name = call
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let id = call
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("call_{}", tool_calls.len() + 1));
            let arguments = value_to_arguments(call.get("args"));
            tool_calls.push(ToolCall {
                id,
                name,
                arguments,
            });
        }
    }
}

pub(crate) fn parse_usage(value: Option<&Value>) -> Option<Usage> {
    let usage = value?;
    Usage::from_parts(
        usage.get("promptTokenCount").and_then(Value::as_u64),
        usage.get("candidatesTokenCount").and_then(Value::as_u64),
        usage.get("totalTokenCount").and_then(Value::as_u64),
    )
}

pub(crate) fn stop_reason_from(raw: &str, has_tool_calls: bool) -> Option<StopReason> {
    let reason = match raw.to_ascii_uppercase().as_str() {
        "STOP" if has_tool_calls => StopReason::ToolUse,
        "STOP" => StopReason::EndTurn,
        "MAX_TOKENS" => StopReason::MaxTokens,
        "SAFETY" | "RECITATION" | "BLOCKLIST" | "PROHIBITED_CONTENT" | "SPII" | "IMAGE_SAFETY" => {
            StopReason::ContentFilter
        }
        other => StopReason::Other(other.to_string()),
    };
    Some(reason)
}
