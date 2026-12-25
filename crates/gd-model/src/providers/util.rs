use serde_json::Value;

pub(crate) struct PreparedRequest {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Value,
}

impl PreparedRequest {
    pub fn header_refs(&self) -> Vec<(&str, &str)> {
        self.headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect()
    }
}

pub(crate) fn content_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

/// Normalize tool-call arguments to the string form used by the model-facing tools.
pub(crate) fn value_to_arguments(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "{}".to_string(),
        Some(Value::String(raw)) => raw.clone(),
        Some(other) => serde_json::to_string(other).unwrap_or_else(|_| "{}".to_string()),
    }
}

/// Parse tool-call arguments for providers that require a JSON object/input value.
pub(crate) fn arguments_to_value(raw: &str) -> Value {
    if raw.trim().is_empty() {
        return Value::Object(serde_json::Map::new());
    }
    serde_json::from_str(raw).unwrap_or_else(|_| Value::Object(serde_json::Map::new()))
}

pub(crate) fn provider_error_message(value: &Value) -> Option<String> {
    if let Some(err) = value.get("error") {
        if let Some(text) = err.as_str() {
            return Some(text.to_string());
        }
        if let Some(text) = err.get("message").and_then(Value::as_str) {
            return Some(text.to_string());
        }
    }
    value
        .get("message")
        .and_then(Value::as_str)
        .map(str::to_string)
}

pub(crate) fn error_message_from_sse_data(data: &str) -> Option<String> {
    match serde_json::from_str::<Value>(data) {
        Ok(value) => provider_error_message(&value),
        Err(_) if !data.trim().is_empty() => Some(data.trim().to_string()),
        Err(_) => None,
    }
}
