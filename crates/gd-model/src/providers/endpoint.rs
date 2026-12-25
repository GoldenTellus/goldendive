use std::time::Duration;

use crate::egress::{default_hosts_for_provider, EgressPolicy};
use crate::retry::RetryPolicy;
use crate::sse::SseLimits;
use crate::transport::{
    HttpClientConfig, TransportError, DEFAULT_CONNECT_TIMEOUT, DEFAULT_MAX_RESPONSE_BYTES,
    DEFAULT_READ_TIMEOUT, DEFAULT_TIMEOUT,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderKind {
    OpenAi,
    OpenAiCompatible,
    Qwen,
    Anthropic,
    Gemini,
}

impl ProviderKind {
    pub fn id(self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::OpenAiCompatible => "openai-compatible",
            Self::Qwen => "qwen",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
        }
    }

    pub fn default_base_url(self) -> Option<&'static str> {
        match self {
            Self::OpenAi => Some("https://api.openai.com/v1"),
            Self::OpenAiCompatible => None,
            Self::Qwen => Some("https://dashscope.aliyuncs.com/compatible-mode/v1"),
            Self::Anthropic => Some("https://api.anthropic.com"),
            Self::Gemini => Some("https://generativelanguage.googleapis.com/v1beta"),
        }
    }

    pub fn default_api_key_env(self) -> Option<&'static str> {
        match self {
            Self::OpenAi => Some("OPENAI_API_KEY"),
            Self::OpenAiCompatible => None,
            Self::Qwen => Some("DASHSCOPE_API_KEY"),
            Self::Anthropic => Some("ANTHROPIC_API_KEY"),
            Self::Gemini => Some("GEMINI_API_KEY"),
        }
    }

    pub fn default_hosts(self) -> &'static [&'static str] {
        default_hosts_for_provider(self.id())
    }

    pub fn is_openai_compatible(self) -> bool {
        matches!(self, Self::OpenAi | Self::OpenAiCompatible | Self::Qwen)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderEndpoint {
    pub kind: ProviderKind,
    pub base_url: String,
    pub model: String,
    /// Optional env/Keychain key name override; defaults are per-provider.
    pub api_key_env: Option<String>,
}

impl ProviderEndpoint {
    pub fn new(kind: ProviderKind, model: impl Into<String>) -> Self {
        Self {
            kind,
            base_url: kind.default_base_url().unwrap_or("").to_string(),
            model: model.into(),
            api_key_env: None,
        }
    }

    pub fn custom(
        kind: ProviderKind,
        base_url: impl Into<String>,
        model: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            base_url: base_url.into(),
            model: model.into(),
            api_key_env: None,
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    pub fn with_api_key_env(mut self, env: impl Into<String>) -> Self {
        self.api_key_env = Some(env.into());
        self
    }

    pub fn base_url(&self) -> &str {
        self.base_url.trim().trim_end_matches('/')
    }

    pub fn validate(&self) -> Result<(), TransportError> {
        if self.base_url().is_empty() {
            return Err(TransportError::InvalidRequest(format!(
                "base_url is required for {}",
                self.kind.id()
            )));
        }
        if self.model.trim().is_empty() {
            return Err(TransportError::InvalidRequest("model is required".into()));
        }
        Ok(())
    }

    pub fn api_key_env_names(&self) -> Vec<String> {
        if let Some(env) = &self.api_key_env {
            return vec![env.clone()];
        }
        let mut names = Vec::new();
        if let Some(env) = self.kind.default_api_key_env() {
            names.push(env.to_string());
        }
        names.push(format!(
            "GOLDENDIVE_KEY_{}",
            self.kind.id().replace('-', "_").to_ascii_uppercase()
        ));
        names
    }

    pub fn missing_secret_error(&self) -> TransportError {
        let env = self.api_key_env_names().join(" or ");
        TransportError::MissingSecret { env }
    }
}

#[derive(Debug, Clone)]
pub struct ProviderOptions {
    pub request_timeout: Duration,
    pub connect_timeout: Duration,
    pub read_timeout: Duration,
    pub max_response_bytes: usize,
    pub sse_limits: SseLimits,
    pub retry: RetryPolicy,
}

impl Default for ProviderOptions {
    fn default() -> Self {
        Self {
            request_timeout: DEFAULT_TIMEOUT,
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            read_timeout: DEFAULT_READ_TIMEOUT,
            max_response_bytes: DEFAULT_MAX_RESPONSE_BYTES,
            sse_limits: SseLimits::default(),
            retry: RetryPolicy::none(),
        }
    }
}

impl ProviderOptions {
    pub(crate) fn http_config(self, egress: EgressPolicy, provider: &str) -> HttpClientConfig {
        HttpClientConfig {
            request_timeout: self.request_timeout,
            connect_timeout: self.connect_timeout,
            read_timeout: self.read_timeout,
            max_response_bytes: self.max_response_bytes,
            sse_limits: self.sse_limits,
            retry: self.retry,
            egress,
            provider: Some(provider.to_string()),
        }
    }
}
