//! Public configuration and environment key resolution for [`crate::OpenAiCompatibleStt`].

use std::fmt;

use crate::openai_request::has_control_chars;

pub const DEFAULT_STT_TIMEOUT_MS: u64 = 60_000;
pub const DEFAULT_STT_MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
pub const DEFAULT_STT_MAX_AUDIO_MS: u64 = 120_000;

/// Configuration for [`crate::OpenAiCompatibleStt`].
#[derive(Clone)]
pub struct SttConfig {
    /// Base URL (`https://api.openai.com/v1`) or full `.../audio/transcriptions`.
    pub endpoint: String,
    /// Model name, e.g. `whisper-1` or `gpt-4o-transcribe`.
    pub model: String,
    /// Bearer API key; never logged or included in errors.
    pub api_key: String,
    /// Optional ISO-639 language hint (e.g. `zh`, `en`).
    pub language: Option<String>,
    /// Total request timeout in milliseconds (default 60_000).
    pub timeout_ms: u64,
    /// Response body cap in bytes (default 2 MiB).
    pub max_response_bytes: usize,
    /// Maximum accepted audio duration in milliseconds (default 120_000).
    pub max_audio_ms: u64,
}

impl Default for SttConfig {
    fn default() -> Self {
        Self {
            endpoint: String::new(),
            model: String::new(),
            api_key: String::new(),
            language: None,
            timeout_ms: DEFAULT_STT_TIMEOUT_MS,
            max_response_bytes: DEFAULT_STT_MAX_RESPONSE_BYTES,
            max_audio_ms: DEFAULT_STT_MAX_AUDIO_MS,
        }
    }
}

impl SttConfig {
    pub fn new(
        endpoint: impl Into<String>,
        model: impl Into<String>,
        api_key: impl Into<String>,
    ) -> Self {
        Self {
            endpoint: endpoint.into(),
            model: model.into(),
            api_key: api_key.into(),
            ..Self::default()
        }
    }

    pub fn with_language(mut self, language: impl Into<String>) -> Self {
        let language = language.into();
        let trimmed = language.trim();
        self.language = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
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

    pub fn with_max_audio_ms(mut self, max_audio_ms: u64) -> Self {
        self.max_audio_ms = max_audio_ms;
        self
    }
}

impl fmt::Debug for SttConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SttConfig")
            .field("endpoint", &self.endpoint)
            .field("model", &self.model)
            .field("api_key", &"<redacted>")
            .field("language", &self.language)
            .field("timeout_ms", &self.timeout_ms)
            .field("max_response_bytes", &self.max_response_bytes)
            .field("max_audio_ms", &self.max_audio_ms)
            .finish()
    }
}

/// Resolve an API key from an environment variable without persisting it.
pub fn api_key_from_env(env_var: &str) -> Result<String, String> {
    let name = env_var.trim();
    if name.is_empty() || has_control_chars(name) {
        return Err("stt api key environment variable name is invalid".into());
    }
    let value = std::env::var(name)
        .map_err(|_| format!("stt api key environment variable {name} is not set"))?;
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(format!("stt api key environment variable {name} is empty"));
    }
    if has_control_chars(trimmed) {
        return Err(format!(
            "stt api key environment variable {name} contains invalid characters"
        ));
    }
    Ok(trimmed.to_string())
}
