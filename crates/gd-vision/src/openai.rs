//! OpenAI-compatible chat-completions vision provider.

use std::fmt;

use serde_json::{json, Value};

use crate::endpoint::openai_chat_url;
use crate::http::post_json;
use crate::image::prepare_image;
use crate::provider::{
    validate_api_key, validate_prompt, validate_system, AskOptions, VisionProvider,
    DEFAULT_MAX_RESPONSE_BYTES, DEFAULT_TIMEOUT_MS,
};
use crate::VisionError;

/// Vision provider speaking the OpenAI chat-completions multimodal API.
///
/// `api_key` is redacted from `Debug` output and never included in errors.
#[derive(Clone, PartialEq, Eq)]
pub struct OpenAiCompatibleVision {
    pub endpoint: String,
    pub model: String,
    pub api_key: String,
    pub timeout_ms: u64,
    pub max_response_bytes: usize,
}

impl OpenAiCompatibleVision {
    /// `endpoint` may be a base URL (`https://api.openai.com/v1`) or a full
    /// `/chat/completions` URL.
    pub fn new(
        endpoint: impl Into<String>,
        model: impl Into<String>,
        api_key: impl Into<String>,
    ) -> Self {
        Self {
            endpoint: endpoint.into(),
            model: model.into(),
            api_key: api_key.into(),
            timeout_ms: DEFAULT_TIMEOUT_MS,
            max_response_bytes: DEFAULT_MAX_RESPONSE_BYTES,
        }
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

impl Default for OpenAiCompatibleVision {
    fn default() -> Self {
        Self {
            endpoint: "https://api.openai.com/v1".to_string(),
            model: String::new(),
            api_key: String::new(),
            timeout_ms: DEFAULT_TIMEOUT_MS,
            max_response_bytes: DEFAULT_MAX_RESPONSE_BYTES,
        }
    }
}

impl fmt::Debug for OpenAiCompatibleVision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenAiCompatibleVision")
            .field("endpoint", &self.endpoint)
            .field("model", &self.model)
            .field("api_key", &"[redacted]")
            .field("timeout_ms", &self.timeout_ms)
            .field("max_response_bytes", &self.max_response_bytes)
            .finish()
    }
}

impl VisionProvider for OpenAiCompatibleVision {
    fn name(&self) -> &str {
        "openai-compatible"
    }

    fn ask(&self, image: &[u8], prompt: &str, opts: &AskOptions) -> Result<String, VisionError> {
        validate_prompt(prompt)?;
        validate_system(opts.system.as_deref())?;
        let image = prepare_image(image)?;
        let url = openai_chat_url(&self.endpoint)?;
        validate_api_key(&self.api_key)?;
        let mut messages = Vec::new();
        if let Some(system) = opts.system.as_deref().filter(|s| !s.trim().is_empty()) {
            messages.push(json!({"role": "system", "content": system}));
        }
        let data_url = format!("data:{};base64,{}", image.mime, image.base64);
        messages.push(json!({
            "role": "user",
            "content": [
                {"type": "text", "text": prompt},
                {"type": "image_url", "image_url": {"url": data_url}},
            ],
        }));
        let body = json!({
            "model": self.model,
            "max_tokens": opts.effective_max_tokens(),
            "messages": messages,
        });
        let headers: [(&str, String); 3] = [
            ("Authorization", format!("Bearer {}", self.api_key)),
            ("Content-Type", "application/json".to_string()),
            ("Accept", "application/json".to_string()),
        ];
        let response = post_json(
            &url,
            &headers,
            &body,
            self.timeout_ms,
            self.max_response_bytes,
            &self.api_key,
        )?;
        parse_openai_text(&response)
    }
}

/// Extract `choices[0].message.content` from a chat-completions response.
/// Content may be a string or an array of `{type:"text", text}` parts.
pub fn parse_openai_text(value: &Value) -> Result<String, VisionError> {
    let content = value
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .and_then(|choice| choice.get("message"))
        .and_then(|message| message.get("content"))
        .ok_or_else(|| {
            VisionError::new("invalid_response", "missing choices[0].message.content")
        })?;
    let text = match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => {
            let mut out = String::new();
            for part in parts {
                if part.get("type").and_then(Value::as_str) == Some("text") {
                    if let Some(text) = part.get("text").and_then(Value::as_str) {
                        out.push_str(text);
                    }
                }
            }
            out
        }
        _ => {
            return Err(VisionError::new(
                "invalid_response",
                "unsupported message content type",
            ))
        }
    };
    if text.trim().is_empty() {
        return Err(VisionError::new(
            "empty_response",
            "provider returned an empty response",
        ));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_missing_empty_and_malformed_content() {
        assert_eq!(
            parse_openai_text(&json!({"choices": []})).unwrap_err().code,
            "invalid_response"
        );
        assert_eq!(
            parse_openai_text(&json!({"choices": [{"message": {"content": ""}}]}))
                .unwrap_err()
                .code,
            "empty_response"
        );
        assert_eq!(
            parse_openai_text(&json!({"choices": [{"message": {"content": 3}}]}))
                .unwrap_err()
                .code,
            "invalid_response"
        );
        assert_eq!(
            parse_openai_text(&json!({"choices": [{"message": {"content": []}}]}))
                .unwrap_err()
                .code,
            "empty_response"
        );
    }
}
