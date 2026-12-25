//! Desktop session vertical slice: Tauri commands ↔ in-process session service
//! ↔ gd-mcp ControlPlane/LiveRuntimeBackend ↔ helper Unix socket.
//!
//! Dry-run is the default and never dispatches OS input. Helper/planner errors
//! are structured 503 responses; approvals use the real SafetyGate path.

pub mod commands;
pub mod error;
pub mod model;
pub mod planner;
pub mod redact;
pub mod runtime;
pub mod service;
pub mod stream;
pub mod types;
mod util;

pub use commands::{
    approve_task, list_pending_approval, session_status, stop_task, submit_task, task_history,
    task_status, SESSION_STATE_EVENT,
};
pub use error::SessionError;
pub use runtime::DesktopTaskRuntime;
pub use service::{open_default_task_store, SessionService};
pub use stream::{
    map_engine_event, SessionEventSink, SessionStepEvent, TaskEventSink, TauriSessionEventSink,
    SESSION_STEP_EVENT,
};
pub use types::{
    PendingApprovalView, ReceiptView, SessionHistoryEntry, SessionHistoryView, SessionStateEvent,
    SessionStatusView, SessionTaskView, StopTaskResult, SubmitTaskRequest, TaskErrorView,
    TaskState, TaskStepView, DEFAULT_MODE, HISTORY_LIMIT, SESSION_LIMITATIONS, SESSION_MODES,
};
