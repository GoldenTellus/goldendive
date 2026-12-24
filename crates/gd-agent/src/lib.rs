//! Agent planning/verification contracts: budget, judge, verifier, closing readback and playbooks.
#![forbid(unsafe_code)]

pub mod budget;
pub mod closing;
pub mod judge;
pub mod playbook;
pub mod session;
mod session_types;
pub mod verifier;

pub use budget::{AgentBudget, BudgetState, RunLimits};
pub use closing::{can_close, ClosingGuard};
pub use judge::{parse_verdict, Verdict};
pub use playbook::{Playbook, PlaybookSet, PlaybookSource};
pub use session::{run_session, PlanRequest, Planner, SessionConfig, SessionOutcome, StopReason};
pub use verifier::Verifier;
