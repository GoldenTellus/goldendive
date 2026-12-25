//! Anthropic Messages API request builder (non-streaming and SSE streaming).

use serde_json::{json, Map, Value};

use crate::chat::{ChatRequest, Role};
use crate::secret::SecretString;
use crate::transport::TransportError;

use super::endpoint::ProviderEndpoint;
use super::util::{arguments_to_value, PreparedRequest};

pub(crate) use super::anthropic_response::decode_response;
pub(crate) use super::anthropic_stream::StreamState;

const ANTHROPIC_VERSION: &str = "2023-06-01";
const DEFAULT_MAX_TOKENS: u32 = 4096;

pub(crate) fn build_request(
    endpoint: &ProviderEndpoint,
    request: &ChatRequest,
    secret: &SecretString,
    stream: bool,
) -> Result<PreparedRequest, TransportError> {
    let model = request.model.as_deref().unwrap_or(&endpoint.model);
    let mut system_parts: Vec<String> = Vec::new();
    if let Some(system) = request.system.as_deref().filter(|s| !s.is_empty()) {
        system_parts.push(system.to_string());
    }
    let mut messages: Vec<Value> = Vec::new();
    let mut last_was_tool_result = false;
    for message in &request.messages {
        match message.role {
            Role::System => {
                if !message.content.is_empty() {
                    system_parts.push(message.content.clone());
                }
            }
            Role::User => {
                messages.push(json!({
                    "role": "user",
                    "content": [{"type": "text", "text": message.content}]
                }));
                last_was_tool_result = false;
            }
            Role::Assistant => {
                let mut content = Vec::new();
                if !message.content.is_empty() {
                    content.push(json!({"type": "text", "text": message.content}));
                }
                for call in &message.tool_calls {
                    content.push(json!({
                        "type": "tool_use",
                        "id": call.id,
                        "name": call.name,
                        "input": arguments_to_value(&call.arguments)
                    }));
                }
                if content.is_empty() {
                    content.push(json!({"type": "text", "text": ""}));
                }
                messages.push(json!({"role": "assistant", "content": content}));
                last_was_tool_result = false;
            }
            Role::Tool => {
                let block = json!({
                    "type": "tool_result",
                    "tool_use_id": message.tool_call_id.clone().unwrap_or_default(),
                    "content": message.content
                });
                if last_was_tool_result {
                    if let Some(array) = messages
                        .last_mut()
                        .and_then(|message| message.get_mut("content"))
                        .and_then(Value::as_array_mut)
                    {
                        array.push(block);
                    }
                } else {
                    messages.push(json!({"role": "user", "content": [block]}));
                    last_was_tool_result = true;
                }
            }
        }
    }

    let mut body = Map::new();
    body.insert("model".into(), json!(model));
    body.insert(
        "max_tokens".into(),
        json!(request.max_tokens.unwrap_or(DEFAULT_MAX_TOKENS)),
    );
    body.insert("messages".into(), Value::Array(messages));
    body.insert("stream".into(), json!(stream));
    if !system_parts.is_empty() {
        body.insert("system".into(), json!(system_parts.join("\n\n")));
    }
    if let Some(temperature) = request.temperature {
        body.insert("temperature".into(), json!(temperature));
    }
    if !request.tools.is_empty() {
        let tools: Vec<Value> = request
            .tools
            .iter()
            .map(|tool| {
                let mut entry = Map::new();
                entry.insert("name".into(), json!(tool.name));
                if let Some(description) = &tool.description {
                    entry.insert("description".into(), json!(description));
                }
                entry.insert("input_schema".into(), tool.parameters.clone());
                Value::Object(entry)
            })
            .collect();
        body.insert("tools".into(), Value::Array(tools));
    }

    let base = endpoint.base_url();
    let url = if base.ends_with("/v1") {
        format!("{base}/messages")
    } else {
        format!("{base}/v1/messages")
    };
    let accept = if stream {
        "text/event-stream"
    } else {
        "application/json"
    };
    Ok(PreparedRequest {
        url,
        headers: vec![
            ("x-api-key".into(), secret.expose().to_string()),
            ("anthropic-version".into(), ANTHROPIC_VERSION.into()),
            ("accept".into(), accept.into()),
        ],
        body: Value::Object(body),
    })
}
