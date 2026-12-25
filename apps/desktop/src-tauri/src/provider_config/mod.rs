//! BYOK/provider `config.json` read/save service for the desktop shell.
//!
//! Only provider metadata (`name`, `base_url`, `model`, `api_key_env`) and the
//! selected provider are editable from the UI. Raw API keys are never accepted,
//! returned or persisted: `api_key_env` is validated as an environment variable
//! *name* and key presence is reported as a boolean via `ProcessEnv` (the same
//! semantics as `goldendive doctor`). Every save is validated with `gd-config`
//! before an atomic 0600 write and then reloaded.

pub mod commands;
#[cfg(test)]
mod tests;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gd_config::{Config, ProcessEnv, ProviderConfig, SecretEnv};
use gd_platform::StatePaths;
use serde::{Deserialize, Serialize};

pub use commands::{provider_config_get, provider_config_save};

pub const PROVIDER_CONFIG_NOTE: &str = "Only environment variable names are stored in config.json; raw API keys are never accepted, returned or written to disk. Key presence is checked with the same env lookup as `goldendive doctor`.";
const MAX_PROVIDERS: usize = 32;

pub type EnvLookup = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConfigCommandError {
    pub status: u16,
    pub code: String,
    pub message: String,
}

impl ConfigCommandError {
    fn new(status: u16, code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            status,
            code: code.into(),
            message: message.into(),
        }
    }

    fn invalid(code: &str, message: impl Into<String>) -> Self {
        Self::new(400, code, message)
    }

    fn unavailable(code: &str, message: impl Into<String>) -> Self {
        Self::new(503, code, message)
    }

    fn internal(message: impl Into<String>) -> Self {
        Self::new(500, "config_io_failed", message)
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderEntryView {
    pub name: String,
    pub base_url: String,
    pub model: String,
    pub api_key_env: Option<String>,
    pub key_present: bool,
    pub convention: String,
    pub stream: bool,
    pub live: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfigView {
    pub path: String,
    pub exists: bool,
    /// ok | missing | invalid
    pub state: String,
    pub providers: Vec<ProviderEntryView>,
    pub selected_provider: Option<String>,
    pub poll_ms: u64,
    pub traces: bool,
    pub allowed_providers: Vec<String>,
    pub allowed_deciders: Vec<String>,
    pub error: Option<String>,
    pub note: String,
    pub simulated: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderInput {
    pub name: String,
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub api_key_env: Option<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderConfigSaveInput {
    pub providers: Vec<ProviderInput>,
    #[serde(default)]
    pub provider: Option<String>,
}

pub struct ProviderConfigService {
    config_dir: Option<PathBuf>,
    env: EnvLookup,
}

impl ProviderConfigService {
    pub fn from_environment() -> Self {
        let config_dir = StatePaths::current().map(|paths| paths.config_dir);
        Self {
            config_dir,
            env: Arc::new(|name: &str| ProcessEnv.get(name)),
        }
    }

    pub fn new(config_dir: impl Into<PathBuf>, env: EnvLookup) -> Self {
        Self {
            config_dir: Some(config_dir.into()),
            env,
        }
    }

    fn config_path(&self) -> Result<PathBuf, ConfigCommandError> {
        let dir = self.config_dir.as_ref().ok_or_else(|| {
            ConfigCommandError::unavailable(
                "config_unavailable",
                "cannot resolve the per-user config directory (HOME is not set)",
            )
        })?;
        Ok(dir.join("config.json"))
    }

    pub fn load(&self) -> Result<ProviderConfigView, ConfigCommandError> {
        let path = self.config_path()?;
        let exists = path.is_file();
        if !exists {
            return Ok(self.missing_view(&path));
        }
        match Config::from_file(&path) {
            Ok(config) => Ok(self.view_from_config(&path, &config)),
            Err(error) => Ok(ProviderConfigView {
                path: path.display().to_string(),
                exists: true,
                state: "invalid".into(),
                providers: Vec::new(),
                selected_provider: None,
                poll_ms: 250,
                traces: false,
                allowed_providers: Vec::new(),
                allowed_deciders: Vec::new(),
                error: Some(error.message().to_string()),
                note: PROVIDER_CONFIG_NOTE.to_string(),
                simulated: false,
            }),
        }
    }

    pub fn save(
        &self,
        input: ProviderConfigSaveInput,
    ) -> Result<ProviderConfigView, ConfigCommandError> {
        let path = self.config_path()?;
        validate_input(&input)?;
        let existing = Config::from_file(&path).unwrap_or_default();
        let mut providers = Vec::with_capacity(input.providers.len());
        for entry in &input.providers {
            let previous = existing.provider(&entry.name).cloned();
            providers.push(ProviderConfig {
                name: entry.name.trim().to_string(),
                base_url: entry.base_url.trim().to_string(),
                model: entry.model.trim().to_string(),
                api_key_env: normalize_env_name(entry.api_key_env.as_deref()),
                convention: previous
                    .as_ref()
                    .map(|provider| provider.convention.clone())
                    .unwrap_or_default(),
                stream: previous
                    .as_ref()
                    .map(|provider| provider.stream)
                    .unwrap_or(true),
                live: previous
                    .as_ref()
                    .map(|provider| provider.live)
                    .unwrap_or(false),
            });
        }
        let config = Config {
            providers,
            provider: normalize_optional(input.provider.as_deref()),
            poll_ms: existing.poll_ms,
            traces: existing.traces,
            allowed_providers: existing.allowed_providers.clone(),
            allowed_deciders: existing.allowed_deciders.clone(),
        };
        config
            .validate()
            .map_err(|error| ConfigCommandError::invalid("config_invalid", error.message()))?;
        let text = serde_json::to_string_pretty(&config)
            .map_err(|error| ConfigCommandError::internal(format!("serialize config: {error}")))?;
        let document = format!("{text}\n");
        // Re-parse through gd-config as a second validation gate.
        Config::from_json(&document)
            .map_err(|error| ConfigCommandError::invalid("config_invalid", error.message()))?;
        reject_embedded_env_secrets(&document, &config, &self.env)?;
        write_atomic(&path, &document)?;
        let reloaded = Config::from_file(&path).map_err(|error| {
            ConfigCommandError::internal(format!("reload saved config: {}", error.message()))
        })?;
        Ok(self.view_from_config(&path, &reloaded))
    }

    fn missing_view(&self, path: &Path) -> ProviderConfigView {
        ProviderConfigView {
            path: path.display().to_string(),
            exists: false,
            state: "missing".into(),
            providers: Vec::new(),
            selected_provider: None,
            poll_ms: 250,
            traces: false,
            allowed_providers: Vec::new(),
            allowed_deciders: Vec::new(),
            error: None,
            note: PROVIDER_CONFIG_NOTE.to_string(),
            simulated: false,
        }
    }

    fn view_from_config(&self, path: &Path, config: &Config) -> ProviderConfigView {
        ProviderConfigView {
            path: path.display().to_string(),
            exists: true,
            state: "ok".into(),
            providers: config
                .providers
                .iter()
                .map(|provider| ProviderEntryView {
                    name: provider.name.clone(),
                    base_url: provider.base_url.clone(),
                    model: provider.model.clone(),
                    api_key_env: provider.api_key_env.clone(),
                    key_present: provider
                        .api_key_env
                        .as_deref()
                        .map(|name| (self.env)(name).is_some_and(|value| !value.trim().is_empty()))
                        .unwrap_or(false),
                    convention: provider.convention.clone(),
                    stream: provider.stream,
                    live: provider.live,
                })
                .collect(),
            selected_provider: config.provider.clone(),
            poll_ms: config.poll_ms,
            traces: config.traces,
            allowed_providers: config.allowed_providers.clone(),
            allowed_deciders: config.allowed_deciders.clone(),
            error: None,
            note: PROVIDER_CONFIG_NOTE.to_string(),
            simulated: false,
        }
    }
}

fn validate_input(input: &ProviderConfigSaveInput) -> Result<(), ConfigCommandError> {
    if input.providers.len() > MAX_PROVIDERS {
        return Err(ConfigCommandError::invalid(
            "config_invalid",
            format!("at most {MAX_PROVIDERS} providers are supported"),
        ));
    }
    for entry in &input.providers {
        if entry.name.trim().is_empty() || entry.model.trim().is_empty() {
            return Err(ConfigCommandError::invalid(
                "config_invalid",
                "provider name and model are required",
            ));
        }
        if entry.name.chars().count() > 128 || entry.model.chars().count() > 256 {
            return Err(ConfigCommandError::invalid(
                "config_invalid",
                "provider name or model is too long",
            ));
        }
        if entry.base_url.chars().count() > 2048 {
            return Err(ConfigCommandError::invalid(
                "config_invalid",
                "base_url is too long",
            ));
        }
        for (label, value) in [
            ("name", &entry.name),
            ("base_url", &entry.base_url),
            ("model", &entry.model),
        ] {
            if value.chars().any(|ch| ch.is_control()) {
                return Err(ConfigCommandError::invalid(
                    "config_invalid",
                    format!("{label} contains control characters"),
                ));
            }
        }
        if let Some(raw) = entry.api_key_env.as_deref() {
            let trimmed = raw.trim();
            if !trimmed.is_empty() && !is_valid_env_name(trimmed) {
                return Err(ConfigCommandError::invalid(
                    "invalid_api_key_env",
                    "api_key_env must be an environment variable name (A-Z, 0-9, _), not a secret value",
                ));
            }
        }
    }
    Ok(())
}

fn is_valid_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    name.len() <= 64 && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn normalize_env_name(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn normalize_optional(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn reject_embedded_env_secrets(
    document: &str,
    config: &Config,
    env: &EnvLookup,
) -> Result<(), ConfigCommandError> {
    for provider in &config.providers {
        let Some(name) = provider.api_key_env.as_deref() else {
            continue;
        };
        let Some(value) = env(name) else {
            continue;
        };
        let value = value.trim();
        if value.len() >= 4 && document.contains(value) {
            return Err(ConfigCommandError::invalid(
                "secret_value_rejected",
                "config contains a value that matches a configured environment secret; raw API keys must never be stored in config.json",
            ));
        }
    }
    Ok(())
}

fn write_atomic(path: &Path, text: &str) -> Result<(), ConfigCommandError> {
    let dir = path
        .parent()
        .ok_or_else(|| ConfigCommandError::internal("config path has no parent directory"))?;
    ensure_config_dir(dir)?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("config.json");
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let temp = dir.join(format!(".{file_name}.tmp-{}-{nanos}", std::process::id()));
    let result = (|| {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp).map_err(|error| {
            ConfigCommandError::internal(format!("create temp config: {error}"))
        })?;
        file.write_all(text.as_bytes())
            .and_then(|_| file.sync_all())
            .map_err(|error| ConfigCommandError::internal(format!("write config: {error}")))?;
        drop(file);
        std::fs::rename(&temp, path)
            .map_err(|error| ConfigCommandError::internal(format!("replace config: {error}")))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn ensure_config_dir(dir: &Path) -> Result<(), ConfigCommandError> {
    if let Ok(meta) = std::fs::symlink_metadata(dir) {
        if meta.file_type().is_symlink() {
            return Err(ConfigCommandError::invalid(
                "insecure_config_dir",
                "config directory must not be a symlink",
            ));
        }
        if !meta.is_dir() {
            return Err(ConfigCommandError::internal(
                "config path parent is not a directory",
            ));
        }
    } else {
        std::fs::create_dir_all(dir).map_err(|error| {
            ConfigCommandError::internal(format!("create config dir {}: {error}", dir.display()))
        })?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(|error| {
            ConfigCommandError::internal(format!("chmod config dir {}: {error}", dir.display()))
        })?;
    }
    Ok(())
}
