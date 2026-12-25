//! Gemini generateContent / streamGenerateContent request builder.

use serde_json::{json, Map, Value};

use crate::chat::{ChatRequest, Role};
use crate::secret::SecretString;
use crate::transport::TransportError;

use super::endpoint::ProviderEndpoint;
use super::util::{arguments_to_value, PreparedRequest};

pub(crate) use super::gemini_response::decode_response;
pub(crate) use super::gemini_stream::StreamState;

fn model_segment(model: &str) -> Result<String, TransportError> {
    let trimmed = model.trim();
    let raw = trimmed.strip_prefix("models/").unwrap_or(trimmed);
    if raw.is_empty()
        || raw
            .chars()
            .any(|c| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_')))
    {
        return Err(TransportError::InvalidRequest(
            "invalid Gemini model name".into(),
        ));
    }
    Ok(raw.to_string())
}

fn tool_response_value(content: &str) -> Value {
    match serde_json::from_str::<Value>(content) {
        Ok(value @ Value::Object(_)) => value,
        _ => json!({"result": content}),
    }
}

pub(crate) fn build_request(
    endpoint: &ProviderEndpoint,
    request: &ChatRequest,
    secret: &SecretString,
    stream: bool,
) -> Result<PreparedRequest, TransportError> {
    let model = request.model.as_deref().unwrap_or(&endpoint.model);
    let segment = model_segment(model)?;
    let mut system_parts: Vec<String> = Vec::new();
    if let Some(system) = request.system.as_deref().filter(|s| !s.is_empty()) {
        system_parts.push(system.to_string());
    }
    let mut contents: Vec<Value> = Vec::new();
    for message in &request.messages {
        match message.role {
            Role::System => {
                if !message.content.is_empty() {
                    system_parts.push(message.content.clone());
                }
            }
            Role::User => {
                contents.push(json!({
                    "role": "user",
                    "parts": [{"text": message.content}]
                }));
            }
            Role::Assistant => {
                let mut parts = Vec::new();
                if !message.content.is_empty() {
                    parts.push(json!({"text": message.content}));
                }
                for call in &message.tool_calls {
                    parts.push(json!({
                        "functionCall": {
                            "name": call.name,
                            "args": arguments_to_value(&call.arguments)
                        }
                    }));
                }
                if parts.is_empty() {
                    parts.push(json!({"text": ""}));
                }
                contents.push(json!({"role": "model", "parts": parts}));
            }
            Role::Tool => {
                let name = message
                    .name
                    .clone()
                    .or_else(|| message.tool_call_id.clone())
                    .unwrap_or_else(|| "tool".to_string());
                contents.push(json!({
                    "role": "user",
                    "parts": [{
                        "functionResponse": {
                            "name": name,
                            "response": tool_response_value(&message.content)
                        }
                    }]
                }));
            }
        }
    }

    let mut body = Map::new();
    body.insert("contents".into(), Value::Array(contents));
    if !system_parts.is_empty() {
        body.insert(
            "systemInstruction".into(),
            json!({"parts": [{"text": system_parts.join("\n\n")}]}),
        );
    }
    if !request.tools.is_empty() {
        let declarations: Vec<Value> = request
            .tools
            .iter()
            .map(|tool| {
                let mut decl = Map::new();
                decl.insert("name".into(), json!(tool.name));
                if let Some(description) = &tool.description {
                    decl.insert("description".into(), json!(description));
                }
                decl.insert("parameters".into(), tool.parameters.clone());
                Value::Object(decl)
            })
            .collect();
        body.insert(
            "tools".into(),
            json!([{"functionDeclarations": declarations}]),
        );
    }
    let mut generation = Map::new();
    if let Some(max_tokens) = request.max_tokens {
        generation.insert("maxOutputTokens".into(), json!(max_tokens));
    }
    if let Some(temperature) = request.temperature {
        generation.insert("temperature".into(), json!(temperature));
    }
    if !generation.is_empty() {
        body.insert("generationConfig".into(), Value::Object(generation));
    }

    let base = endpoint.base_url();
    let method = if stream {
        "streamGenerateContent"
    } else {
        "generateContent"
    };
    let url = if stream {
        format!("{base}/models/{segment}:{method}?alt=sse")
    } else {
        format!("{base}/models/{segment}:{method}")
    };
    let accept = if stream {
        "text/event-stream"
    } else {
        "application/json"
    };
    Ok(PreparedRequest {
        url,
        headers: vec![
            ("x-goog-api-key".into(), secret.expose().to_string()),
            ("accept".into(), accept.into()),
        ],
        body: Value::Object(body),
    })
}
