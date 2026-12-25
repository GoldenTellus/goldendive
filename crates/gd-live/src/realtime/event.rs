//! Protocol-neutral realtime voice types shared by codecs, the WebSocket session
//! driver and the local voice/agent bridges.

use std::fmt;

use gd_model::{EgressPolicy, SecretString};
use serde_json::Value;

use crate::state::LivePhase;

/// Realtime provider dialects supported by the built-in JSON codecs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RealtimeProvider {
    /// Qwen Direct (DashScope realtime WebSocket).
    QwenDirect,
    /// OpenAI Realtime WebSocket.
    OpenAiRealtime,
    /// Seed Realtime (Volcengine) style JSON events.
    SeedRealtime,
}

impl RealtimeProvider {
    pub const ALL: [Self; 3] = [Self::QwenDirect, Self::OpenAiRealtime, Self::SeedRealtime];

    pub fn id(self) -> &'static str {
        match self {
            Self::QwenDirect => "qwen-direct",
            Self::OpenAiRealtime => "openai-realtime",
            Self::SeedRealtime => "seed-realtime",
        }
    }

    /// Provider key understood by [`EgressPolicy`].
    pub fn egress_provider(self) -> &'static str {
        match self {
            Self::QwenDirect => "qwen",
            Self::OpenAiRealtime => "openai",
            Self::SeedRealtime => "seed",
        }
    }

    pub fn default_host(self) -> &'static str {
        match self {
            Self::QwenDirect => "dashscope.aliyuncs.com",
            Self::OpenAiRealtime => "api.openai.com",
            Self::SeedRealtime => "openspeech.bytedance.com",
        }
    }

    pub fn default_hosts(self) -> &'static [&'static str] {
        match self {
            Self::QwenDirect => &["dashscope.aliyuncs.com", "dashscope-intl.aliyuncs.com"],
            Self::OpenAiRealtime => &["api.openai.com"],
            Self::SeedRealtime => &["openspeech.bytedance.com"],
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            Self::QwenDirect => "qwen3.8-omni-flash-realtime",
            Self::OpenAiRealtime => "gpt-realtime",
            Self::SeedRealtime => "seed-realtime",
        }
    }

    pub fn api_key_env(self) -> &'static str {
        match self {
            Self::QwenDirect => "DASHSCOPE_API_KEY",
            Self::OpenAiRealtime => "OPENAI_API_KEY",
            Self::SeedRealtime => "SEED_REALTIME_API_KEY",
        }
    }

    /// Default secure WebSocket URL for a model (wss only).
    pub fn default_url(self, model: &str) -> String {
        let path = match self {
            Self::QwenDirect => "/api-ws/v1/realtime",
            Self::OpenAiRealtime => "/v1/realtime",
            Self::SeedRealtime => "/api/v3/realtime/dialogue",
        };
        format!("wss://{}{}?model={}", self.default_host(), path, model)
    }

    /// Egress policy allowing only this provider's default hosts over wss.
    pub fn egress_policy(self) -> EgressPolicy {
        EgressPolicy::new(
            [self.egress_provider()],
            self.default_hosts().iter().copied(),
            false,
        )
    }
}

/// Endpoint configuration for a realtime provider connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RealtimeEndpoint {
    pub provider: RealtimeProvider,
    pub url: String,
    pub model: String,
    pub api_key_env: Option<String>,
}

impl RealtimeEndpoint {
    pub fn new(provider: RealtimeProvider, model: impl Into<String>) -> Self {
        let model = model.into();
        let url = provider.default_url(&model);
        Self {
            provider,
            url,
            model,
            api_key_env: None,
        }
    }

    pub fn custom(
        provider: RealtimeProvider,
        url: impl Into<String>,
        model: impl Into<String>,
    ) -> Self {
        Self {
            provider,
            url: url.into(),
            model: model.into(),
            api_key_env: None,
        }
    }

    pub fn with_api_key_env(mut self, env: impl Into<String>) -> Self {
        self.api_key_env = Some(env.into());
        self
    }

    pub fn api_key_env_names(&self) -> Vec<String> {
        if let Some(env) = &self.api_key_env {
            return vec![env.clone()];
        }
        let mut names = vec![self.provider.api_key_env().to_string()];
        names.push(format!(
            "GOLDENDIVE_KEY_{}",
            self.provider.id().replace('-', "_").to_ascii_uppercase()
        ));
        names
    }

    pub fn egress_policy(&self) -> EgressPolicy {
        self.provider.egress_policy()
    }

    /// Validate model name and ws/wss URL shape (host allowlist is checked by egress).
    pub fn validate(&self) -> Result<(), LiveError> {
        if self.model.trim().is_empty()
            || !self
                .model
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        {
            return Err(LiveError::InvalidEndpoint(format!(
                "invalid realtime model {:?}",
                self.model
            )));
        }
        let rest = self
            .url
            .strip_prefix("wss://")
            .or_else(|| self.url.strip_prefix("ws://"))
            .ok_or_else(|| {
                LiveError::InvalidEndpoint(format!("scheme must be ws or wss: {}", self.url))
            })?;
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        if authority.is_empty() || authority.contains('@') {
            return Err(LiveError::InvalidEndpoint(
                "URL must have a host and no userinfo".into(),
            ));
        }
        if authority.starts_with(':') {
            return Err(LiveError::InvalidEndpoint("URL has no host".into()));
        }
        Ok(())
    }
}

/// Server VAD / turn detection configuration sent in `session.update`.
#[derive(Debug, Clone, PartialEq)]
pub enum TurnDetection {
    ServerVad {
        threshold: f32,
        prefix_padding_ms: u32,
        silence_duration_ms: u32,
    },
    Disabled,
}

impl Default for TurnDetection {
    fn default() -> Self {
        Self::ServerVad {
            threshold: 0.5,
            prefix_padding_ms: 500,
            silence_duration_ms: 500,
        }
    }
}

/// Function/tool definition exposed to the realtime model.
#[derive(Debug, Clone, PartialEq)]
pub struct RealtimeTool {
    pub name: String,
    pub description: Option<String>,
    pub parameters: Value,
}

impl RealtimeTool {
    pub fn new(name: impl Into<String>, parameters: Value) -> Self {
        Self {
            name: name.into(),
            description: None,
            parameters,
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }
}

/// Session configuration sent by `session.update` / `session.config`.
#[derive(Debug, Clone, PartialEq)]
pub struct RealtimeSessionConfig {
    pub model: String,
    pub instructions: Option<String>,
    pub voice: Option<String>,
    pub input_audio_format: String,
    pub output_audio_format: String,
    pub turn_detection: Option<TurnDetection>,
    pub tools: Vec<RealtimeTool>,
    pub transcription_model: Option<String>,
}

impl RealtimeSessionConfig {
    pub fn new(model: impl Into<String>) -> Self {
        Self {
            model: model.into(),
            instructions: None,
            voice: None,
            input_audio_format: "pcm16".into(),
            output_audio_format: "pcm16".into(),
            turn_detection: Some(TurnDetection::default()),
            tools: Vec::new(),
            transcription_model: None,
        }
    }

    pub fn with_instructions(mut self, instructions: impl Into<String>) -> Self {
        self.instructions = Some(instructions.into());
        self
    }

    pub fn with_voice(mut self, voice: impl Into<String>) -> Self {
        self.voice = Some(voice.into());
        self
    }

    pub fn with_turn_detection(mut self, turn_detection: Option<TurnDetection>) -> Self {
        self.turn_detection = turn_detection;
        self
    }

    pub fn with_tools(mut self, tools: impl IntoIterator<Item = RealtimeTool>) -> Self {
        self.tools = tools.into_iter().collect();
        self
    }

    pub fn with_transcription_model(mut self, model: impl Into<String>) -> Self {
        self.transcription_model = Some(model.into());
        self
    }

    pub fn validate(&self) -> Result<(), LiveError> {
        if self.model.trim().is_empty() {
            return Err(LiveError::Config("session model is required".into()));
        }
        if self.input_audio_format != "pcm16" || self.output_audio_format != "pcm16" {
            return Err(LiveError::Config(
                "only pcm16 input/output audio formats are supported".into(),
            ));
        }
        if self.tools.iter().any(|t| t.name.trim().is_empty()) {
            return Err(LiveError::Config("tool name must not be empty".into()));
        }
        Ok(())
    }
}

/// Outgoing protocol-neutral events encoded by a provider codec.
#[derive(Debug, Clone, PartialEq)]
pub enum RealtimeClientEvent {
    SessionUpdate {
        session: RealtimeSessionConfig,
    },
    AudioAppend {
        pcm: Vec<u8>,
    },
    AudioCommit,
    ResponseCreate,
    ResponseCancel,
    ItemTruncate {
        item_id: String,
        content_index: u32,
        audio_end_ms: u64,
    },
    ToolResult {
        call_id: String,
        output: String,
    },
}

/// Why playback/response was interrupted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterruptReason {
    Muted,
    BargeIn,
    Cancelled,
    Server,
    PlayerStopped,
}

impl InterruptReason {
    pub fn id(self) -> &'static str {
        match self {
            Self::Muted => "muted",
            Self::BargeIn => "barge_in",
            Self::Cancelled => "cancelled",
            Self::Server => "server",
            Self::PlayerStopped => "player_stopped",
        }
    }
}

/// Terminal reason for a realtime session run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveStopReason {
    Muted,
    Cancelled,
    Closed,
    AuthFailed,
    MaxAttempts,
    ProtocolError,
}

/// Normalized provider events surfaced by a codec and the session driver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RealtimeEvent {
    /// Live session phase transition (mirrors [`crate::state::LiveSessionState`]).
    Phase {
        phase: LivePhase,
    },
    SessionCreated {
        session_id: Option<String>,
        model: Option<String>,
    },
    SessionUpdated {
        model: Option<String>,
    },
    SpeechStarted,
    SpeechStopped,
    UserTranscript {
        text: String,
        is_final: bool,
    },
    AssistantTranscript {
        text: String,
        is_final: bool,
    },
    AudioDelta {
        bytes: Vec<u8>,
        response_id: Option<String>,
        item_id: Option<String>,
    },
    AudioDone {
        response_id: Option<String>,
        item_id: Option<String>,
    },
    ResponseStarted {
        response_id: Option<String>,
    },
    ResponseDone {
        response_id: Option<String>,
        status: Option<String>,
    },
    ToolCallDelta {
        call_id: String,
        name: Option<String>,
        arguments_delta: String,
    },
    ToolCall {
        call_id: String,
        name: String,
        arguments: String,
    },
    Interrupted {
        reason: InterruptReason,
    },
    Error {
        code: Option<String>,
        message: String,
    },
    Closed {
        code: Option<u16>,
        reason: String,
    },
    /// Disconnect detected; the session will revalidate/refetch and never replay.
    Reconnecting {
        attempt: u8,
        delay_ms: u64,
        revalidate: bool,
        replay: bool,
    },
    Reconnected {
        attempt: u8,
    },
    Stopped {
        reason: LiveStopReason,
    },
}

/// Application-level commands accepted by the session driver loop.
#[derive(Debug, Clone, PartialEq)]
pub enum RealtimeCommand {
    UpdateSession(RealtimeSessionConfig),
    AppendAudio(Vec<u8>),
    CommitAudio,
    CreateResponse,
    CancelResponse {
        item_id: Option<String>,
        audio_end_ms: Option<u64>,
    },
    ToolResult {
        call_id: String,
        output: String,
    },
    SetMuted(bool),
    Close,
}

/// Errors from realtime endpoint validation, connection, protocol and session run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveError {
    Config(String),
    InvalidEndpoint(String),
    MissingSecret(String),
    EgressDenied(String),
    AuthFailed(String),
    ConnectTimeout,
    ConnectFailed(String),
    WebSocket(String),
    Protocol(String),
    MessageTooLarge { bytes: usize, max: usize },
    Cancelled,
    ReconnectExhausted { attempts: u8 },
}

impl LiveError {
    /// Authentication failures never retry.
    pub fn is_auth(&self) -> bool {
        matches!(self, Self::AuthFailed(_))
    }

    pub fn retryable(&self) -> bool {
        matches!(
            self,
            Self::ConnectTimeout | Self::ConnectFailed(_) | Self::WebSocket(_)
        )
    }
}

impl fmt::Display for LiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(message) => write!(f, "invalid realtime config: {message}"),
            Self::InvalidEndpoint(message) => write!(f, "invalid realtime endpoint: {message}"),
            Self::MissingSecret(env) => write!(f, "missing realtime secret {env}"),
            Self::EgressDenied(message) => write!(f, "egress denied: {message}"),
            Self::AuthFailed(message) => write!(f, "authentication failed: {message}"),
            Self::ConnectTimeout => write!(f, "realtime connect timeout"),
            Self::ConnectFailed(message) => write!(f, "realtime connect failed: {message}"),
            Self::WebSocket(message) => write!(f, "websocket error: {message}"),
            Self::Protocol(message) => write!(f, "protocol error: {message}"),
            Self::MessageTooLarge { bytes, max } => {
                write!(f, "message too large: {bytes} bytes (max {max})")
            }
            Self::Cancelled => write!(f, "cancelled"),
            Self::ReconnectExhausted { attempts } => {
                write!(f, "reconnect exhausted after {attempts} attempts")
            }
        }
    }
}

impl std::error::Error for LiveError {}

/// Heuristic auth-failure classifier for transport/server error text.
pub(crate) fn is_auth_text(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    [
        "401",
        "403",
        "unauthorized",
        "forbidden",
        "invalid_api_key",
        "invalid api key",
        "authentication_error",
        "authentication failed",
        "incorrect api key",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

/// Redact a secret from error/diagnostic text (defense in depth).
pub(crate) fn redact_message(message: &str, secret: &SecretString) -> String {
    gd_model::secret::redact_text(message, &[secret.expose()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_defaults_and_egress_policy() {
        for provider in RealtimeProvider::ALL {
            let endpoint = RealtimeEndpoint::new(provider, provider.default_model());
            assert!(endpoint.url.starts_with("wss://"));
            assert!(endpoint.validate().is_ok());
            assert!(
                endpoint.url.contains(provider.default_host()),
                "{} default URL should use its provider host",
                provider.id()
            );
            let _ = provider.egress_policy();
        }
        assert!(RealtimeEndpoint::custom(
            RealtimeProvider::OpenAiRealtime,
            "http://example.test",
            "m"
        )
        .validate()
        .is_err());
        assert!(RealtimeEndpoint::custom(
            RealtimeProvider::OpenAiRealtime,
            "wss://user:pass@api.openai.com/v1/realtime",
            "m"
        )
        .validate()
        .is_err());
        assert!(
            RealtimeEndpoint::new(RealtimeProvider::OpenAiRealtime, "bad model")
                .validate()
                .is_err()
        );
    }

    #[test]
    fn session_config_validation_and_auth_classifier() {
        let cfg = RealtimeSessionConfig::new("m");
        assert!(cfg.validate().is_ok());
        let mut bad = cfg.clone();
        bad.input_audio_format = "g711".into();
        assert!(bad.validate().is_err());
        assert!(is_auth_text("HTTP error: 401 Unauthorized"));
        assert!(is_auth_text("invalid_api_key"));
        assert!(!is_auth_text("serialization error"));
        assert!(!is_auth_text("upstream 500"));
    }
}
