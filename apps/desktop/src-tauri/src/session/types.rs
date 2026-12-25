//! Serialized session DTOs shared by Tauri commands, events and the React UI.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::probe::HelperHealth;

pub const HISTORY_LIMIT: usize = 32;
pub const DEFAULT_MODE: &str = "dry-run";
pub const SESSION_MODES: [&str; 3] = ["dry-run", "background", "drive"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskState {
    Idle,
    Running,
    Done,
    Error,
    Stopped,
    Timeout,
}

impl TaskState {
    pub fn parse(value: &str) -> Self {
        match value {
            "running" => Self::Running,
            "done" => Self::Done,
            "error" => Self::Error,
            "stopped" => Self::Stopped,
            "timeout" => Self::Timeout,
            _ => Self::Idle,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Running => "running",
            Self::Done => "done",
            Self::Error => "error",
            Self::Stopped => "stopped",
            Self::Timeout => "timeout",
        }
    }

    pub fn is_terminal(self) -> bool {
        !matches!(self, Self::Idle | Self::Running)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskErrorView {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskStepView {
    pub step: u64,
    pub tool: String,
    pub app: Option<String>,
    pub effect: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptView {
    pub step_id: Option<String>,
    pub ok: bool,
    pub effect: String,
    pub route: Option<String>,
    pub error_code: Option<String>,
    pub hint: Option<String>,
    pub evidence: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingApprovalView {
    pub approval_id: String,
    pub name: String,
    pub args: Value,
    pub app: String,
    pub target: Value,
    pub secure_field: bool,
    pub reason: String,
    pub drive_consent: bool,
    pub approval_seconds: u64,
    pub expires_at_ms: u64,
    pub remaining_ms: u64,
    pub expired: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionTaskView {
    pub task_id: String,
    pub status: TaskState,
    pub mode: String,
    pub apps: Vec<String>,
    pub max_turns: u64,
    pub max_seconds: u64,
    pub approve: String,
    pub approval_seconds: u64,
    pub steps: Vec<TaskStepView>,
    pub steps_total: u64,
    pub receipts: Vec<ReceiptView>,
    pub pending: Option<PendingApprovalView>,
    pub result: Option<Value>,
    pub error: Option<TaskErrorView>,
    pub summary: String,
    pub started_at_ms: u64,
    pub updated_at_ms: u64,
    pub simulated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionHistoryEntry {
    pub task_id: String,
    pub status: TaskState,
    pub mode: String,
    pub apps: Vec<String>,
    pub summary: String,
    pub step_count: usize,
    pub steps_total: u64,
    pub effect: Option<String>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub started_at_ms: u64,
    pub updated_at_ms: u64,
    pub simulated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionHistoryView {
    pub entries: Vec<SessionHistoryEntry>,
    pub limit: usize,
    pub count: usize,
    pub simulated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StopTaskResult {
    pub stopped: bool,
    pub task: Option<SessionTaskView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueSummaryView {
    pub max_concurrent: usize,
    pub active: usize,
    pub waiting_approval: usize,
    pub history_count: usize,
    pub history_limit: usize,
    pub persisted: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalSummaryView {
    pub pending: bool,
    pub count: usize,
    pub approval_id: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStatusView {
    pub state: String,
    pub simulated: bool,
    pub live_probe: bool,
    pub mode: String,
    pub default_mode: String,
    pub modes: Vec<String>,
    pub helper: HelperHealth,
    pub socket_path: String,
    pub helper_available: bool,
    pub active_task_id: Option<String>,
    pub active_status: Option<TaskState>,
    pub pending_approval: Option<PendingApprovalView>,
    pub queue: QueueSummaryView,
    pub approval: ApprovalSummaryView,
    pub history_count: usize,
    pub detail: String,
    pub limitations: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStateEvent {
    pub status: SessionStatusView,
    pub current_task: Option<SessionTaskView>,
    pub history: Vec<SessionHistoryEntry>,
}

/// Request accepted by the in-process session service (Tauri command args).
#[derive(Debug, Clone, Default)]
pub struct SubmitTaskRequest {
    pub instruction: String,
    pub apps: Option<Vec<String>>,
    pub mode: Option<String>,
    pub max_turns: Option<u64>,
    pub max_seconds: Option<u64>,
    pub approve: Option<String>,
    pub approval_seconds: Option<u64>,
    pub drive_consent: Option<bool>,
}

pub const SESSION_LIMITATIONS: [&str; 5] = [
    "In-process session service (no CLI spawning): one active /agent/task slot via gd-mcp ControlPlane; no persistent DeskQueue.",
    "Task history is bounded and redacted; the desktop environment persists task rows and terminal history entries in a SQLite TaskStore when available (in-memory otherwise).",
    "Dry-run is the default and never dispatches OS input; background dispatch goes through the helper socket; drive requires explicit consent plus an Allow confirmation.",
    "Deterministic line-DSL planner is always available; a configured provider + key enables a one-shot gd-agent ModelPlanner for prose, otherwise planner errors are 503 planner_unavailable.",
    "Approval/consent uses the real gd-safety SafetyGate path; the multi-turn gd-agent Session loop is not yet wired into the desktop.",
];

pub fn session_limit_entries(entries: &mut Vec<SessionHistoryEntry>) {
    if entries.len() > HISTORY_LIMIT {
        let keep_from = entries.len() - HISTORY_LIMIT;
        entries.drain(0..keep_from);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_state_roundtrips_control_plane_names() {
        for state in [
            TaskState::Idle,
            TaskState::Running,
            TaskState::Done,
            TaskState::Error,
            TaskState::Stopped,
            TaskState::Timeout,
        ] {
            assert_eq!(TaskState::parse(state.as_str()), state);
            assert_eq!(
                serde_json::to_string(&state).unwrap(),
                format!("\"{}\"", state.as_str())
            );
        }
        assert!(TaskState::Done.is_terminal());
        assert!(!TaskState::Running.is_terminal());
    }
}
