//! Channel protocol constants, core types, configuration and structured errors.
use std::time::Duration;

use serde_json::json;

use crate::http::{json_response, HttpResponse};

pub use crate::channel::status::{
    AttachedChannel, ChannelEventKind, ChannelStatus, DelegateOutcome, DelegateVerdict,
    FollowupUnit, ResidentFollowup,
};

/// Versioned channel protocol identifier (attach/tools/call JSON + SSE events).
pub const CHANNEL_PROTOCOL: &str = "goldendive.channel.v1";
pub const CHANNEL_ATTACH_PATH: &str = "/channel/attach";
pub const CHANNEL_TOOLS_PATH: &str = "/channel/tools";
pub const CHANNEL_CALL_PATH: &str = "/channel/call";

/// Delegate idle watchdog (scope OS-24 / G-02).
pub const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(180);
/// stdio backend hard timeout (scope OS-24 / G-02).
pub const DEFAULT_STDIO_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// Standby wait (scope OS-24 / F-02).
pub const DEFAULT_STANDBY_TIMEOUT: Duration = Duration::from_secs(150);
/// Resident window after a `{shift}` edit (scope OS-25 / F-02).
pub const DEFAULT_RESIDENT_TIMEOUT: Duration = Duration::from_secs(15 * 60);
pub const DEFAULT_CALL_TIMEOUT: Duration = Duration::from_secs(30);
pub const MAX_CALL_TIMEOUT: Duration = DEFAULT_STDIO_TIMEOUT;

pub const MAX_CLIENT_CHARS: usize = 64;
pub const MAX_BRIDGE_CHARS: usize = 80;
pub const MAX_MODEL_CHARS: usize = 60;
pub const MAX_CHANNELS: usize = 8;
pub const MAX_PENDING_CALLS: usize = 16;
pub const MAX_STREAMS_PER_CHANNEL: usize = 4;
pub const MAX_EVENT_LOG: usize = 64;
pub const MAX_TOOL_ARGS_BYTES: usize = 64 * 1024;
pub const MAX_RESULT_BYTES: usize = 1024 * 1024;
pub const MAX_DELEGATE_TEXT_CHARS: usize = 2000;

/// Built-in channel/decider types. OpenCode, Codex and other clients are
/// external MCP clients only and never attach as a channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChannelType {
    ClaudeCode,
    Antigravity,
}

impl ChannelType {
    pub const ALL: [ChannelType; 2] = [ChannelType::ClaudeCode, ChannelType::Antigravity];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude-code",
            Self::Antigravity => "antigravity",
        }
    }

    /// Strict parse: only canonical names are accepted (fail closed).
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "claude-code" => Some(Self::ClaudeCode),
            "antigravity" => Some(Self::Antigravity),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelState {
    Attached,
    Standby,
    Resident,
    Detached,
}

impl ChannelState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Attached => "attached",
            Self::Standby => "standby",
            Self::Resident => "resident",
            Self::Detached => "detached",
        }
    }
}

/// Tunables for the hub; tests shorten timeouts via struct update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelConfig {
    pub idle_timeout: Duration,
    pub stdio_timeout: Duration,
    pub standby_timeout: Duration,
    pub resident_timeout: Duration,
    pub call_timeout: Duration,
    pub max_call_timeout: Duration,
    pub max_channels: usize,
    pub max_pending_calls: usize,
    pub max_streams_per_channel: usize,
    pub max_event_log: usize,
    pub max_tool_args_bytes: usize,
    pub max_result_bytes: usize,
}

impl Default for ChannelConfig {
    fn default() -> Self {
        Self {
            idle_timeout: DEFAULT_IDLE_TIMEOUT,
            stdio_timeout: DEFAULT_STDIO_TIMEOUT,
            standby_timeout: DEFAULT_STANDBY_TIMEOUT,
            resident_timeout: DEFAULT_RESIDENT_TIMEOUT,
            call_timeout: DEFAULT_CALL_TIMEOUT,
            max_call_timeout: MAX_CALL_TIMEOUT,
            max_channels: MAX_CHANNELS,
            max_pending_calls: MAX_PENDING_CALLS,
            max_streams_per_channel: MAX_STREAMS_PER_CHANNEL,
            max_event_log: MAX_EVENT_LOG,
            max_tool_args_bytes: MAX_TOOL_ARGS_BYTES,
            max_result_bytes: MAX_RESULT_BYTES,
        }
    }
}

/// Structured channel error mapped directly to an HTTP status/code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelError {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
}

impl ChannelError {
    pub fn new(status: u16, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(400, "invalid_args", message)
    }

    pub fn not_found(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(404, code, message)
    }

    pub fn forbidden(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(403, code, message)
    }

    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(409, code, message)
    }

    pub fn unavailable(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(503, code, message)
    }

    pub fn to_response(&self) -> HttpResponse {
        json_response(
            self.status,
            json!({"error": {"code": self.code, "message": self.message}})
                .to_string()
                .into_bytes(),
        )
    }
}

/// Timing helper for tests that build short-timeout hubs.
pub fn millis_u64(duration: Duration) -> u64 {
    duration.as_millis().min(u128::from(u64::MAX)) as u64
}
