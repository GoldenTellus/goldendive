//! BYOK STT provider resolution from per-user `config.json` + environment.
//!
//! Only the configured environment variable *name* is stored in `config.json`;
//! the key value is read from the injected environment lookup (production uses
//! `gd_config::ProcessEnv`, i.e. `std::env`). Keys are never persisted, logged,
//! or echoed in errors. `Debug` output redacts the resolved key.

use std::fmt;
use std::path::Path;
use std::sync::Arc;

use gd_config::Config;
use gd_stt::{OpenAiCompatibleStt, SttConfig};

use crate::session::redact::Redactor;
use crate::voice::error::VoiceError;

pub const STT_TIMEOUT_MS: u64 = 60_000;
const MAX_CONFIG_MESSAGE_CHARS: usize = 256;
const MAX_ENV_NAME_CHARS: usize = 128;

/// Environment variable lookup abstraction (production: `ProcessEnv`).
pub type EnvLookup = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// Resolved STT provider configuration (includes the in-memory key).
#[derive(Clone, PartialEq, Eq)]
pub struct SttProviderSelection {
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub api_key_env: String,
    pub api_key: String,
}

impl fmt::Debug for SttProviderSelection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SttProviderSelection")
            .field("provider", &self.provider)
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key_env", &self.api_key_env)
            .field("api_key", &"<redacted>")
            .finish()
    }
}

fn config_error(message: impl AsRef<str>) -> VoiceError {
    let redactor = Redactor::default();
    VoiceError::unavailable(
        "provider_not_configured",
        redactor.sanitize_bounded(message.as_ref(), MAX_CONFIG_MESSAGE_CHARS),
    )
}

fn valid_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && name.len() <= MAX_ENV_NAME_CHARS
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

/// Resolve the selected provider (or first configured provider) from
/// `config.json`, requiring non-empty `base_url`, `model` and `api_key_env`,
/// and resolve the API key value from the environment lookup.
pub fn resolve_stt_provider(
    config_path: &Path,
    env: &EnvLookup,
) -> Result<SttProviderSelection, VoiceError> {
    let config = Config::from_file(config_path).map_err(|error| {
        config_error(format!("provider config unavailable: {}", error.message()))
    })?;
    let provider = match config.provider.as_deref() {
        Some(name) => config
            .provider(name)
            .ok_or_else(|| config_error(format!("selected provider '{name}' is not configured")))?,
        None => config
            .providers
            .first()
            .ok_or_else(|| config_error("no STT provider is configured"))?,
    };
    let base_url = provider.base_url.trim();
    if base_url.is_empty() {
        return Err(config_error(format!(
            "provider '{}' is missing base_url",
            provider.name
        )));
    }
    let model = provider.model.trim();
    if model.is_empty() {
        return Err(config_error(format!(
            "provider '{}' is missing model",
            provider.name
        )));
    }
    let api_key_env = provider
        .api_key_env
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| config_error(format!("provider '{}' has no api_key_env", provider.name)))?;
    if !valid_env_name(api_key_env) {
        return Err(config_error(format!(
            "provider '{}' api_key_env is not an environment variable name",
            provider.name
        )));
    }
    let api_key = env(api_key_env)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            VoiceError::unavailable(
                "stt_key_missing",
                format!("STT API key environment variable {api_key_env} is not set or empty"),
            )
        })?;
    Ok(SttProviderSelection {
        provider: provider.name.clone(),
        base_url: base_url.to_string(),
        model: model.to_string(),
        api_key_env: api_key_env.to_string(),
        api_key,
    })
}

/// Build the cloud STT adapter; construction errors are redacted and bounded.
pub fn build_openai_stt(
    selection: &SttProviderSelection,
    language: Option<&str>,
) -> Result<OpenAiCompatibleStt, VoiceError> {
    let mut config = SttConfig::new(
        selection.base_url.clone(),
        selection.model.clone(),
        selection.api_key.clone(),
    )
    .with_timeout_ms(STT_TIMEOUT_MS);
    if let Some(language) = language {
        config = config.with_language(language);
    }
    OpenAiCompatibleStt::new(config).map_err(|message| {
        let redactor = Redactor::new([selection.api_key.clone()]);
        VoiceError::unavailable(
            "stt_unavailable",
            redactor.sanitize_bounded(&message, MAX_CONFIG_MESSAGE_CHARS),
        )
    })
}

/// Collect configured provider key values (for error/event redaction).
pub fn provider_secret_values(config_path: &Path, env: &EnvLookup) -> Vec<String> {
    let Ok(config) = Config::from_file(config_path) else {
        return Vec::new();
    };
    config
        .providers
        .iter()
        .filter_map(|provider| provider.api_key_env.as_deref())
        .filter_map(|name| env(name))
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect()
}
