//! Agent planning/verification contracts: budget, judge, verifier, closing readback and playbooks.
#![forbid(unsafe_code)]

pub mod budget;
pub mod closing;
pub mod control;
pub mod events;
pub mod judge;
pub mod model_planner;
pub mod planner;
pub mod playbook;
pub mod session;
mod session_types;
pub mod task_store;
pub mod thread;
pub mod tools;
pub mod verifier;

pub use budget::{AgentBudget, BudgetState, RunLimits};
pub use closing::{can_close, ClosingGuard};
pub use control::SessionHandle;
pub use events::{AgentEvent, AgentEventSink, CollectAgentEvents, NoopAgentEvents};
pub use judge::{parse_verdict, Verdict};
pub use model_planner::{
    provider_kind_for_config, ModelPlanner, ModelPlannerConfig, PlannerInitError,
};
pub use planner::{
    accumulate_usage, parse_reply_text, AgentPlanner, FakePlanner, FakeProviderPlanner,
    PlannerContext, PlannerError, PlannerFuture, PlannerReply, SyncPlannerAdapter,
};
pub use playbook::{Playbook, PlaybookSet, PlaybookSource};
pub use session::{
    run_session, run_session_state, run_session_with, SessionConfig, SessionOptions,
    SessionOutcome, SessionState, StopReason,
};
pub use session_types::{PlanRequest, Planner};
pub use task_store::{HistoryRecord, Task, TaskStatus, TaskStore, TaskStoreError};
pub use thread::{
    LoopControl, Message, Projection, Role, RunControl, SteerInbox, Thread, DEFAULT_CONTEXT_TOKENS,
    DEFAULT_EMPTY_NUDGES, DEFAULT_IMAGE_TOKENS,
};
pub use tools::{
    default_system_prompt, parse_tool_arguments, tool_call_to_line, tool_definitions,
    TOOL_CONTRACT_VERSION,
};
pub use verifier::Verifier;
