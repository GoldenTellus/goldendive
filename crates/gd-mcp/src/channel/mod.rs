//! Channel / Delegate foundation (scope A-05, F-02, G-02, OS-24/OS-27).
//!
//! Versioned JSON + SSE contract:
//! - `POST /channel/attach` (JSON) returns an opaque handle + status;
//!   `GET /channel/attach?...` (SSE) attaches and streams events, starting with
//!   `attached` carrying the handle.
//! - `GET /channel/tools` lists the delegate tool catalog.
//! - `POST /channel/call` forwards a tool invocation to the wired
//!   [`ChannelBackend`] or queues it in a bounded pending queue.
//!
//! Built-in channels/deciders are only `claude-code` and `antigravity`;
//! OpenCode, Codex and other clients are external MCP clients and may not claim
//! a channel. Live Claude Code/Antigravity CLI process integration and a full
//! delegate loop are follow-ups: the backend boundary, stdio JSONL adapter,
//! state machine and tests are real, but no CLI is spawned in CI.
#![forbid(unsafe_code)]

pub mod backend;
pub mod calls;
pub mod decider;
pub mod delegate;
pub mod events;
pub mod hub;
pub mod lifecycle;
pub mod protocol;
pub mod query;
pub mod registry_ops;
pub mod resident;
pub mod router;
pub mod state;
pub mod status;
pub mod stdio;
pub mod subscriptions;
pub mod tools;
pub mod types;

pub use backend::{BackendCall, BackendError, ChannelBackend, UnavailableBackend};
pub use calls::CallResult;
pub use decider::DelegateDecider;
pub use delegate::{DelegateError, DelegateRun, DelegateState};
pub use hub::ChannelHub;
pub use protocol::{AttachRequest, CallRequest};
pub use resident::{decider_channel_type, parse_followup, ShiftEdit};
pub use router::{handle_channel_attach_sse, handle_channel_request, is_channel_path};
pub use state::PendingCall;
pub use status::{
    AttachedChannel, ChannelEventKind, ChannelStatus, DelegateOutcome, DelegateVerdict,
    FollowupUnit, ResidentFollowup,
};
pub use stdio::{StdioBackendConfig, StdioJsonlBackend};
pub use subscriptions::ChannelSubscription;
pub use tools::{delegate_tools, is_delegate_tool, ChannelTool, REPLY_TOOL};
pub use types::{
    ChannelConfig, ChannelError, ChannelState, ChannelType, CHANNEL_ATTACH_PATH, CHANNEL_CALL_PATH,
    CHANNEL_PROTOCOL, CHANNEL_TOOLS_PATH, DEFAULT_CALL_TIMEOUT, DEFAULT_IDLE_TIMEOUT,
    DEFAULT_RESIDENT_TIMEOUT, DEFAULT_STANDBY_TIMEOUT, DEFAULT_STDIO_TIMEOUT, MAX_BRIDGE_CHARS,
    MAX_CALL_TIMEOUT, MAX_CLIENT_CHARS, MAX_MODEL_CHARS,
};
