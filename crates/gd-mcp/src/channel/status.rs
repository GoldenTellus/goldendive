//! Public channel status, attached handle, delegate verdict/outcome types.
use serde_json::{json, Value};

use crate::channel::types::{ChannelState, ChannelType, CHANNEL_PROTOCOL};

/// Public channel status (never contains the attach handle or tool payloads).
#[derive(Debug, Clone, PartialEq)]
pub struct ChannelStatus {
    pub channel_id: String,
    pub channel_type: ChannelType,
    pub client: String,
    pub bridge_id: String,
    pub model: Option<String>,
    pub state: ChannelState,
    pub attached_ms: u64,
    pub idle_remaining_ms: u64,
    pub standby_remaining_ms: Option<u64>,
    pub resident_remaining_ms: Option<u64>,
    pub pending_calls: usize,
    pub subscribers: usize,
}

impl ChannelStatus {
    pub fn standby(&self) -> bool {
        self.state == ChannelState::Standby
    }

    pub fn resident(&self) -> bool {
        self.state == ChannelState::Resident
    }

    pub fn to_json(&self) -> Value {
        json!({
            "protocol": CHANNEL_PROTOCOL,
            "channel_id": self.channel_id,
            "type": self.channel_type.as_str(),
            "client": self.client,
            "bridge_id": self.bridge_id,
            "model": self.model,
            "state": self.state.as_str(),
            "standby": self.standby(),
            "resident": self.resident(),
            "attached_ms": self.attached_ms,
            "idle_remaining_ms": self.idle_remaining_ms,
            "standby_remaining_ms": self.standby_remaining_ms,
            "resident_remaining_ms": self.resident_remaining_ms,
            "pending_calls": self.pending_calls,
            "subscribers": self.subscribers,
        })
    }
}

/// Result of `POST /channel/attach`: an opaque handle plus public status.
#[derive(Debug, Clone, PartialEq)]
pub struct AttachedChannel {
    pub handle: String,
    pub status: ChannelStatus,
}

/// Delegate verdict for one delegated run (scope F-02/G-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DelegateVerdict {
    Done,
    NotDone,
    Timeout,
    Stopped,
    Error,
}

impl DelegateVerdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::NotDone => "not_done",
            Self::Timeout => "timeout",
            Self::Stopped => "stopped",
            Self::Error => "error",
        }
    }
}

/// Outcome of a delegated run; never carries tool arguments or results.
#[derive(Debug, Clone, PartialEq)]
pub struct DelegateOutcome {
    pub run_id: String,
    pub channel_id: String,
    pub verdict: DelegateVerdict,
    pub ok: bool,
    pub text: String,
    pub code: Option<&'static str>,
    pub elapsed_ms: u64,
    pub standby: bool,
}

impl DelegateOutcome {
    pub fn to_json(&self) -> Value {
        json!({
            "protocol": CHANNEL_PROTOCOL,
            "run_id": self.run_id,
            "channel_id": self.channel_id,
            "verdict": self.verdict.as_str(),
            "ok": self.ok,
            "text": self.text,
            "code": self.code,
            "elapsed_ms": self.elapsed_ms,
            "standby": self.standby,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowupUnit {
    Seconds,
    Frames,
}

/// Parsed resident follow-up (direction + amount only).
#[derive(Debug, Clone, PartialEq)]
pub struct ResidentFollowup {
    /// +1 = later/forward on the timeline, -1 = earlier/back.
    pub direction: i8,
    pub amount: f64,
    pub unit: FollowupUnit,
}

/// Channel SSE event types (versioned JSON envelope).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelEventKind {
    Attached,
    Detached,
    Task,
    Steer,
    Call,
    Standby,
    Resident,
    Status,
}

impl ChannelEventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Attached => "attached",
            Self::Detached => "detached",
            Self::Task => "task",
            Self::Steer => "steer",
            Self::Call => "call",
            Self::Standby => "standby",
            Self::Resident => "resident",
            Self::Status => "status",
        }
    }
}
