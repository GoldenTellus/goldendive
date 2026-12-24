use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub name: String,
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub api_key_env: Option<String>,
    #[serde(default)]
    pub convention: String,
    #[serde(default = "default_true")]
    pub stream: bool,
    #[serde(default)]
    pub live: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub providers: Vec<ProviderConfig>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default = "default_poll_ms")]
    pub poll_ms: u64,
    #[serde(default)]
    pub traces: bool,
    #[serde(default)]
    pub allowed_providers: Vec<String>,
    #[serde(default)]
    pub allowed_deciders: Vec<String>,
}

fn default_poll_ms() -> u64 {
    250
}

impl Default for Config {
    fn default() -> Self {
        Self {
            providers: Vec::new(),
            provider: None,
            poll_ms: 250,
            traces: false,
            allowed_providers: Vec::new(),
            allowed_deciders: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    Parse(String),
    Invalid(String),
    MissingKey(String),
}

impl ConfigError {
    pub fn message(&self) -> &str {
        match self {
            ConfigError::Parse(m) | ConfigError::Invalid(m) | ConfigError::MissingKey(m) => m,
        }
    }
}

/// Environment lookup abstraction for API keys (Keychain adapter can implement the same lookup elsewhere).
pub trait SecretEnv {
    fn get(&self, name: &str) -> Option<String>;
}

impl SecretEnv for std::collections::HashMap<String, String> {
    fn get(&self, name: &str) -> Option<String> {
        std::collections::HashMap::get(self, name).cloned()
    }
}

impl Config {
    pub fn from_json(text: &str) -> Result<Self, ConfigError> {
        let cfg: Config =
            serde_json::from_str(text).map_err(|e| ConfigError::Parse(e.to_string()))?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.poll_ms < 50 {
            return Err(ConfigError::Invalid("poll_ms must be >= 50".into()));
        }
        let mut names = std::collections::BTreeSet::new();
        for p in &self.providers {
            if p.name.trim().is_empty() || p.model.trim().is_empty() {
                return Err(ConfigError::Invalid(
                    "provider name and model are required".into(),
                ));
            }
            if !names.insert(p.name.as_str()) {
                return Err(ConfigError::Invalid(format!(
                    "duplicate provider {}",
                    p.name
                )));
            }
            if !(p.base_url.starts_with("http://") || p.base_url.starts_with("https://")) {
                return Err(ConfigError::Invalid(format!(
                    "invalid base_url for {}",
                    p.name
                )));
            }
            if !p.convention.is_empty() && crate::Config::convention_valid(&p.convention).not() {
                return Err(ConfigError::Invalid(format!(
                    "invalid convention {}",
                    p.convention
                )));
            }
        }
        if let Some(default) = &self.provider {
            if !names.contains(default.as_str()) {
                return Err(ConfigError::Invalid(format!(
                    "default provider {default} is not configured"
                )));
            }
        }
        Ok(())
    }

    fn convention_valid(c: &str) -> bool {
        matches!(c, "norm1000" | "norm1000yx" | "norm1" | "pixels")
    }

    pub fn provider(&self, name: &str) -> Option<&ProviderConfig> {
        self.providers.iter().find(|p| p.name == name)
    }

    /// Resolve a provider API key from its configured env var name only (never persisted).
    pub fn resolve_key(&self, provider: &str, env: &dyn SecretEnv) -> Result<String, ConfigError> {
        let p = self
            .provider(provider)
            .ok_or_else(|| ConfigError::Invalid(format!("unknown provider {provider}")))?;
        let env_name = p.api_key_env.as_deref().ok_or_else(|| {
            ConfigError::MissingKey(format!("provider {provider} has no api_key_env"))
        })?;
        env.get(env_name)
            .filter(|k| !k.trim().is_empty())
            .ok_or_else(|| {
                ConfigError::MissingKey(format!("missing secret {env_name} for {provider}"))
            })
    }
}

trait Not {
    fn not(self) -> bool;
}
impl Not for bool {
    fn not(self) -> bool {
        !self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn defaults_and_valid_config() {
        let d = Config::default();
        assert_eq!(d.poll_ms, 250);
        assert!(!d.traces);
        assert!(d.validate().is_ok());
        let json = r#"{"providers":[{"name":"openai","base_url":"https://api.openai.com/v1","model":"gpt","api_key_env":"OPENAI_API_KEY","convention":"norm1000"}],"provider":"openai","poll_ms":250}"#;
        let cfg = Config::from_json(json).unwrap();
        assert!(cfg.provider("openai").unwrap().stream);
        assert!(cfg.provider("missing").is_none());
    }

    #[test]
    fn invalid_config_cases() {
        let dup = Config {
            providers: vec![
                ProviderConfig {
                    name: "a".into(),
                    base_url: "http://x".into(),
                    model: "m".into(),
                    api_key_env: None,
                    convention: String::new(),
                    stream: true,
                    live: false,
                },
                ProviderConfig {
                    name: "a".into(),
                    base_url: "http://y".into(),
                    model: "m".into(),
                    api_key_env: None,
                    convention: String::new(),
                    stream: true,
                    live: false,
                },
            ],
            ..Default::default()
        };
        assert!(matches!(dup.validate(), Err(ConfigError::Invalid(_))));
        let bad_url = Config {
            providers: vec![ProviderConfig {
                name: "a".into(),
                base_url: "ftp://x".into(),
                model: "m".into(),
                api_key_env: None,
                convention: String::new(),
                stream: true,
                live: false,
            }],
            ..Default::default()
        };
        assert!(bad_url.validate().is_err());
        let bad_poll = Config {
            poll_ms: 10,
            ..Default::default()
        };
        assert!(bad_poll.validate().is_err());
        let bad_default = Config {
            provider: Some("missing".into()),
            ..Default::default()
        };
        assert!(bad_default.validate().is_err());
        let bad_conv = Config {
            providers: vec![ProviderConfig {
                name: "a".into(),
                base_url: "http://x".into(),
                model: "m".into(),
                api_key_env: None,
                convention: "bogus".into(),
                stream: true,
                live: false,
            }],
            ..Default::default()
        };
        assert!(bad_conv.validate().is_err());
    }

    #[test]
    fn resolves_keys_only_from_env_and_errors_clearly() {
        let cfg = Config::from_json(r#"{"providers":[{"name":"p","base_url":"http://x","model":"m","api_key_env":"P_KEY"}]}"#).unwrap();
        let mut env = HashMap::new();
        env.insert("P_KEY".to_string(), "secret".to_string());
        assert_eq!(cfg.resolve_key("p", &env).unwrap(), "secret");
        assert!(matches!(
            cfg.resolve_key("missing", &env),
            Err(ConfigError::Invalid(_))
        ));
        assert!(matches!(
            cfg.resolve_key("p", &HashMap::new()),
            Err(ConfigError::MissingKey(_))
        ));
    }
}
