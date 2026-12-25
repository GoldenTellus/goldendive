//! OpenAI-compatible cloud STT adapter (`POST /audio/transcriptions`).
//!
//! Works with OpenAI/Groq/DeepSeek/Bailian/Ark and other compatible endpoints.
//! The API key is only read from config/env, sent as a Bearer header, and
//! redacted from `Debug` output and error messages; it is never persisted or
//! logged. Requests use `reqwest::blocking`, bounded by timeout and response
//! size caps; call `Stt::transcribe` from a blocking thread, not an async runtime.

use std::fmt;
use std::time::Duration;

use reqwest::blocking::Client;
use reqwest::header::{HeaderValue, ACCEPT, AUTHORIZATION, CONTENT_TYPE};

use crate::openai_config::{api_key_from_env, SttConfig};
use crate::openai_request::{has_control_chars, multipart_form, normalize_endpoint};
use crate::openai_response::{parse_transcript, read_capped, sanitize_message, status_error};
use crate::pcm::encode_wav;
use crate::Stt;

/// Cloud STT backend for OpenAI-compatible `/audio/transcriptions` endpoints.
pub struct OpenAiCompatibleStt {
    endpoint: reqwest::Url,
    model: String,
    api_key: String,
    authorization: HeaderValue,
    language: Option<String>,
    timeout_ms: u64,
    max_response_bytes: usize,
    max_audio_ms: u64,
    client: Client,
}

impl fmt::Debug for OpenAiCompatibleStt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenAiCompatibleStt")
            .field("endpoint", &self.endpoint.as_str())
            .field("model", &self.model)
            .field("api_key", &"<redacted>")
            .field("language", &self.language)
            .field("timeout_ms", &self.timeout_ms)
            .field("max_response_bytes", &self.max_response_bytes)
            .field("max_audio_ms", &self.max_audio_ms)
            .finish()
    }
}

impl OpenAiCompatibleStt {
    pub fn new(config: SttConfig) -> Result<Self, String> {
        let endpoint = normalize_endpoint(config.endpoint.trim())?;
        let model = config.model.trim();
        if model.is_empty() {
            return Err("stt model must not be empty".into());
        }
        if has_control_chars(model) {
            return Err("stt model contains invalid characters".into());
        }
        let api_key = config.api_key.trim();
        if api_key.is_empty() {
            return Err("stt api key must not be empty".into());
        }
        if has_control_chars(api_key) {
            return Err("stt api key contains invalid characters".into());
        }
        let language = match config.language.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(language) => {
                if has_control_chars(language) {
                    return Err("stt language contains invalid characters".into());
                }
                Some(language.to_string())
            }
        };
        if config.timeout_ms == 0 {
            return Err("stt timeout_ms must be greater than zero".into());
        }
        if config.max_response_bytes == 0 {
            return Err("stt max_response_bytes must be greater than zero".into());
        }
        if config.max_audio_ms == 0 {
            return Err("stt max_audio_ms must be greater than zero".into());
        }
        let authorization = HeaderValue::from_str(&format!("Bearer {api_key}"))
            .map_err(|_| "stt api key contains invalid header characters".to_string())?;
        let timeout = Duration::from_millis(config.timeout_ms);
        let client = Client::builder()
            .timeout(timeout)
            .connect_timeout(timeout.min(Duration::from_secs(10)))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| "failed to build stt http client".to_string())?;
        Ok(Self {
            endpoint,
            model: model.to_string(),
            api_key: api_key.to_string(),
            authorization,
            language,
            timeout_ms: config.timeout_ms,
            max_response_bytes: config.max_response_bytes,
            max_audio_ms: config.max_audio_ms,
            client,
        })
    }

    /// Build an adapter whose API key is resolved from `api_key_env`.
    pub fn from_env(
        endpoint: impl Into<String>,
        model: impl Into<String>,
        api_key_env: &str,
    ) -> Result<Self, String> {
        let api_key = api_key_from_env(api_key_env)?;
        Self::new(SttConfig::new(endpoint, model, api_key))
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

    pub fn endpoint(&self) -> &str {
        self.endpoint.as_str()
    }

    fn request_failed(&self, error: reqwest::Error) -> String {
        if error.is_timeout() {
            return "stt request timed out".into();
        }
        let raw = format!("stt request failed: {}", error.without_url());
        sanitize_message(&raw, &self.api_key)
    }
}

impl Stt for OpenAiCompatibleStt {
    fn transcribe(&self, samples: &[i16], sample_rate_hz: u32) -> Result<String, String> {
        if sample_rate_hz == 0 {
            return Err("sample rate must be greater than zero".into());
        }
        if samples.is_empty() {
            return Err("audio samples must not be empty".into());
        }
        if self.language.as_deref().is_some_and(has_control_chars) {
            return Err("stt language contains invalid characters".into());
        }
        let samples_u128 = samples.len() as u128;
        let over_limit =
            samples_u128 * 1000 > u128::from(self.max_audio_ms) * u128::from(sample_rate_hz);
        if over_limit {
            return Err(format!(
                "audio exceeds max duration of {} ms",
                self.max_audio_ms
            ));
        }
        if samples_u128 * 2 + 44 > u128::from(u32::MAX) {
            return Err("audio is too large for WAV encoding".into());
        }
        let wav = encode_wav(samples, sample_rate_hz, 1);
        let form = multipart_form(&self.model, self.language.as_deref(), &wav);
        let content_type = HeaderValue::from_str(&form.content_type)
            .map_err(|_| "failed to encode stt request".to_string())?;
        let mut response = self
            .client
            .post(self.endpoint.clone())
            .header(AUTHORIZATION, self.authorization.clone())
            .header(ACCEPT, HeaderValue::from_static("application/json"))
            .header(CONTENT_TYPE, content_type)
            .body(form.bytes)
            .send()
            .map_err(|error| self.request_failed(error))?;
        let status = response.status();
        let (body, truncated) = read_capped(&mut response, self.max_response_bytes)?;
        if !status.is_success() {
            return Err(status_error(status.as_u16(), &body, &self.api_key));
        }
        if truncated {
            return Err(format!(
                "stt response exceeds {} bytes",
                self.max_response_bytes
            ));
        }
        parse_transcript(&body)
    }
}
