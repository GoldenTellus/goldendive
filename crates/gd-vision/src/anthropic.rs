//! Anthropic Messages API vision provider.

use std::fmt;

use serde_json::{json, Value};

use crate::endpoint::validate_endpoint;
use crate::http::post_json;
use crate::image::prepare_image;
use crate::provider::{
    validate_api_key, validate_prompt, validate_secret_field, validate_system, AskOptions,
    VisionProvider, DEFAULT_MAX_RESPONSE_BYTES, DEFAULT_TIMEOUT_MS,
};
use crate::VisionError;

pub const DEFAULT_ANTHROPIC_ENDPOINT: &str = "https://api.anthropic.com/v1/messages";
pub const DEFAULT_ANTHROPIC_VERSION: &str = "2023-06-01";

/// Vision provider speaking the Anthropic Messages API.
///
/// `api_key` is redacted from `Debug` output and never included in errors.
#[derive(Clone, PartialEq, Eq)]
pub struct AnthropicVision {
    pub endpoint: String,
    pub model: String,
    pub api_key: String,
    pub anthropic_version: String,
    pub timeout_ms: u64,
    pub max_response_bytes: usize,
}

impl AnthropicVision {
    pub fn new(model: impl Into<String>, api_key: impl Into<String>) -> Self {
        Self {
            endpoint: DEFAULT_ANTHROPIC_ENDPOINT.to_string(),
            model: model.into(),
            api_key: api_key.into(),
            anthropic_version: DEFAULT_ANTHROPIC_VERSION.to_string(),
            timeout_ms: DEFAULT_TIMEOUT_MS,
            max_response_bytes: DEFAULT_MAX_RESPONSE_BYTES,
        }
    }

    pub fn with_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = endpoint.into();
        self
    }

    pub fn with_anthropic_version(mut self, anthropic_version: impl Into<String>) -> Self {
        self.anthropic_version = anthropic_version.into();
        self
    }

    pub fn with_timeout_ms(mut self, timeout_ms: u64) -> Self {
        self.timeout_ms = timeout_ms;
        self
    }

    pub fn with_max_response_bytes(mut self, max_response_bytes: usize) -> Self {
        self.max_response_bytes = max_response_bytes;
        self
    }
}

impl Default for AnthropicVision {
    fn default() -> Self {
        Self {
            endpoint: DEFAULT_ANTHROPIC_ENDPOINT.to_string(),
            model: String::new(),
            api_key: String::new(),
            anthropic_version: DEFAULT_ANTHROPIC_VERSION.to_string(),
            timeout_ms: DEFAULT_TIMEOUT_MS,
            max_response_bytes: DEFAULT_MAX_RESPONSE_BYTES,
        }
    }
}

impl fmt::Debug for AnthropicVision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AnthropicVision")
            .field("endpoint", &self.endpoint)
            .field("model", &self.model)
            .field("api_key", &"[redacted]")
            .field("anthropic_version", &self.anthropic_version)
            .field("timeout_ms", &self.timeout_ms)
            .field("max_response_bytes", &self.max_response_bytes)
            .finish()
    }
}

impl VisionProvider for AnthropicVision {
    fn name(&self) -> &str {
        "anthropic"
    }

    fn ask(&self, image: &[u8], prompt: &str, opts: &AskOptions) -> Result<String, VisionError> {
        validate_prompt(prompt)?;
        validate_system(opts.system.as_deref())?;
        let image = prepare_image(image)?;
        let url = validate_endpoint(&self.endpoint)?;
        validate_api_key(&self.api_key)?;
        validate_secret_field(
            &self.anthropic_version,
            "invalid_header",
            "anthropic-version",
        )?;
        let mut body = json!({
            "model": self.model,
            "max_tokens": opts.effective_max_tokens(),
            "messages": [{
                "role": "user",
                "content": [
                    {"type": "text", "text": prompt},
                    {
                        "type": "image",
                        "source": {
                            "type": "base64",
                            "media_type": image.mime,
                            "data": image.base64,
                        },
                    },
                ],
            }],
        });
        if let Some(system) = opts.system.as_deref().filter(|s| !s.trim().is_empty()) {
            body["system"] = json!(system);
        }
        let headers: [(&str, String); 4] = [
            ("x-api-key", self.api_key.clone()),
            ("anthropic-version", self.anthropic_version.clone()),
            ("content-type", "application/json".to_string()),
            ("accept", "application/json".to_string()),
        ];
        let response = post_json(
            &url,
            &headers,
            &body,
            self.timeout_ms,
            self.max_response_bytes,
            &self.api_key,
        )?;
        parse_anthropic_text(&response)
    }
}

/// Extract and join `type == "text"` parts from a Messages API `content` array.
pub fn parse_anthropic_text(value: &Value) -> Result<String, VisionError> {
    let parts = value
        .get("content")
        .and_then(Value::as_array)
        .ok_or_else(|| VisionError::new("invalid_response", "missing content array"))?;
    let mut out = String::new();
    for part in parts {
        if part.get("type").and_then(Value::as_str) == Some("text") {
            if let Some(text) = part.get("text").and_then(Value::as_str) {
                out.push_str(text);
            }
        }
    }
    if out.trim().is_empty() {
        return Err(VisionError::new(
            "empty_response",
            "provider returned an empty response",
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_text_parts_and_rejects_empty() {
        let value = json!({"content": [
            {"type": "thinking", "thinking": "hidden"},
            {"type": "text", "text": "hello "},
            {"type": "text", "text": "world"}
        ]});
        assert_eq!(parse_anthropic_text(&value).unwrap(), "hello world");
        assert_eq!(
            parse_anthropic_text(&json!({"content": []}))
                .unwrap_err()
                .code,
            "empty_response"
        );
        assert_eq!(
            parse_anthropic_text(&json!({"content": [{"type": "text", "text": "  "}]}))
                .unwrap_err()
                .code,
            "empty_response"
        );
        assert_eq!(
            parse_anthropic_text(&json!({})).unwrap_err().code,
            "invalid_response"
        );
    }
}
