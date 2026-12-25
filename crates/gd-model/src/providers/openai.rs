//! OpenAI-compatible Chat Completions request builder (also used by Qwen/DashScope).

use serde_json::{json, Map, Value};

use crate::chat::{ChatRequest, Role};
use crate::provider::ReasoningLevel;
use crate::secret::SecretString;
use crate::transport::TransportError;

use super::endpoint::ProviderEndpoint;
use super::util::PreparedRequest;

pub(crate) use super::openai_response::decode_response;
pub(crate) use super::openai_stream::StreamState;

pub(crate) fn build_request(
    endpoint: &ProviderEndpoint,
    request: &ChatRequest,
    secret: &SecretString,
    stream: bool,
) -> Result<PreparedRequest, TransportError> {
    let model = request.model.as_deref().unwrap_or(&endpoint.model);
    let mut messages = Vec::new();
    if let Some(system) = request.system.as_deref().filter(|s| !s.is_empty()) {
        messages.push(json!({"role": "system", "content": system}));
    }
    for message in &request.messages {
        let mut obj = Map::new();
        obj.insert("role".into(), json!(message.role.as_str()));
        obj.insert("content".into(), json!(message.content));
        if message.role == Role::Tool {
            if let Some(id) = &message.tool_call_id {
                obj.insert("tool_call_id".into(), json!(id));
            }
        } else {
            if let Some(name) = &message.name {
                obj.insert("name".into(), json!(name));
            }
            if !message.tool_calls.is_empty() {
                let calls: Vec<Value> = message
                    .tool_calls
                    .iter()
                    .map(|call| {
                        json!({
                            "id": call.id,
                            "type": "function",
                            "function": {"name": call.name, "arguments": call.arguments}
                        })
                    })
                    .collect();
                obj.insert("tool_calls".into(), Value::Array(calls));
            }
        }
        messages.push(Value::Object(obj));
    }

    let mut body = Map::new();
    body.insert("model".into(), json!(model));
    body.insert("messages".into(), Value::Array(messages));
    body.insert("stream".into(), json!(stream));
    if stream {
        body.insert("stream_options".into(), json!({"include_usage": true}));
    }
    if let Some(max_tokens) = request.max_tokens {
        body.insert("max_tokens".into(), json!(max_tokens));
    }
    if let Some(temperature) = request.temperature {
        body.insert("temperature".into(), json!(temperature));
    }
    if endpoint.kind == super::ProviderKind::OpenAi {
        if let Some(effort) = match request.reasoning {
            Some(ReasoningLevel::Low) => Some("low"),
            Some(ReasoningLevel::High) => Some("high"),
            Some(ReasoningLevel::Off) | None => None,
        } {
            body.insert("reasoning_effort".into(), json!(effort));
        }
    }
    if !request.tools.is_empty() {
        let tools: Vec<Value> = request
            .tools
            .iter()
            .map(|tool| {
                let mut function = Map::new();
                function.insert("name".into(), json!(tool.name));
                if let Some(description) = &tool.description {
                    function.insert("description".into(), json!(description));
                }
                function.insert("parameters".into(), tool.parameters.clone());
                json!({"type": "function", "function": function})
            })
            .collect();
        body.insert("tools".into(), Value::Array(tools));
    }

    let accept = if stream {
        "text/event-stream"
    } else {
        "application/json"
    };
    Ok(PreparedRequest {
        url: format!("{}/chat/completions", endpoint.base_url()),
        headers: vec![
            (
                "authorization".into(),
                format!("Bearer {}", secret.expose()),
            ),
            ("accept".into(), accept.into()),
        ],
        body: Value::Object(body),
    })
}
