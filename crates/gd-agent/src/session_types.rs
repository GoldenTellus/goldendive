use gd_core::{ActionEffect, Receipt};
use gd_model::Usage;
use gd_protocol::Mode;

use crate::budget::RunLimits;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanRequest<'a> {
    pub instruction: &'a str,
    pub turn: u8,
    pub feedback: &'a str,
}

/// Synchronous planner boundary (fake or model wrapper) returning line-DSL text.
pub trait Planner {
    fn plan(&mut self, request: &PlanRequest<'_>) -> Result<String, String>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct SessionConfig {
    pub mode: Mode,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub limits: RunLimits,
    pub timeout_ms: Option<u64>,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            mode: Mode::DryRun,
            width: None,
            height: None,
            limits: RunLimits::default(),
            timeout_ms: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    Done,
    Stall,
    Cycle,
    TurnLimit,
    /// Abort was requested through the session RunControl/control handle.
    Aborted,
    /// The planner exceeded the configured per-turn deadline.
    PlannerTimeout,
    /// Model/provider explicitly refused (content filter, safety refusal output).
    Refused(String),
    /// SafetyGate hard deny stopped the turn.
    SafetyDenied(String),
    /// Confirmation/approval was denied, timed out or missing.
    ApprovalDenied(String),
    PlannerError(String),
    MappingError {
        reason: String,
        index: Option<usize>,
    },
    ExecutorError(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SessionOutcome {
    pub turns: u8,
    pub said: Vec<String>,
    pub done: Option<String>,
    pub receipts: Vec<Receipt>,
    pub effect: ActionEffect,
    pub usage: Usage,
    pub stop: StopReason,
}
