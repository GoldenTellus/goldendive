//! Planner/session events for UI, SSE and tests. Events never include provider keys or secrets.

use std::sync::Mutex;

use gd_core::{EngineEvent, Receipt};
use gd_model::{StopReason as ModelStopReason, Usage};
use gd_protocol::Mode;
use gd_safety::ConfirmDecision;

use crate::session_types::StopReason;
use crate::thread::Role;

#[derive(Debug, Clone, PartialEq)]
pub enum AgentEvent {
    ThreadMessage {
        turn: u8,
        role: Role,
        content: String,
        tokens: Option<usize>,
        tool_call_id: Option<String>,
        tool_call_count: usize,
    },
    Projection {
        turn: u8,
        budget_tokens: usize,
        used_tokens: usize,
        kept: usize,
        dropped: usize,
    },
    ThreadMerged {
        added: usize,
        total: usize,
    },
    PlannerStarted {
        turn: u8,
        instruction: String,
        mode: Option<Mode>,
    },
    PlannerDelta {
        turn: u8,
        text: String,
    },
    PlannerToolCallDelta {
        turn: u8,
        index: usize,
        id: Option<String>,
        name: Option<String>,
        arguments_delta: String,
    },
    PlannerStreamError {
        turn: u8,
        message: String,
    },
    PlannerFinished {
        turn: u8,
        text_chars: usize,
        tool_calls: usize,
        usage: Option<Usage>,
        stop_reason: Option<ModelStopReason>,
    },
    Usage {
        turn: u8,
        usage: Usage,
        total: Usage,
    },
    Steer {
        turn: u8,
        text: String,
    },
    EmptyNudge {
        turn: u8,
        text: String,
    },
    ToolCallMalformed {
        turn: u8,
        id: String,
        name: String,
        error: String,
    },
    ApprovalRequested {
        turn: u8,
        summary: String,
    },
    ApprovalDecision {
        turn: u8,
        decision: ConfirmDecision,
    },
    Engine {
        turn: u8,
        event: EngineEvent,
    },
    Receipt {
        turn: u8,
        receipt: Receipt,
    },
    Feedback {
        turn: u8,
        text: String,
    },
    Closing {
        turn: u8,
        all_ok: bool,
        has_done_message: bool,
        confirmed_readback: bool,
        may_finish_early: bool,
    },
    Error {
        turn: Option<u8>,
        message: String,
    },
    Stopped {
        turn: u8,
        reason: StopReason,
    },
}

pub trait AgentEventSink: Send + Sync {
    fn emit(&self, event: &AgentEvent);
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NoopAgentEvents;

impl AgentEventSink for NoopAgentEvents {
    fn emit(&self, _event: &AgentEvent) {}
}

#[derive(Debug, Default)]
pub struct CollectAgentEvents {
    events: Mutex<Vec<AgentEvent>>,
}

impl CollectAgentEvents {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn events(&self) -> Vec<AgentEvent> {
        self.events.lock().expect("events lock").clone()
    }
    pub fn take(&self) -> Vec<AgentEvent> {
        std::mem::take(&mut *self.events.lock().expect("events lock"))
    }
}

impl AgentEventSink for CollectAgentEvents {
    fn emit(&self, event: &AgentEvent) {
        self.events.lock().expect("events lock").push(event.clone());
    }
}
