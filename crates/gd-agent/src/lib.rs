//! Agent planning/verification contracts: budget, judge, verifier, closing readback and playbooks.
#![forbid(unsafe_code)]

pub mod budget;
pub mod closing;
pub mod judge;
pub mod playbook;
pub mod verifier;

pub use budget::{AgentBudget, BudgetState, RunLimits};
pub use closing::{can_close, ClosingGuard};
pub use judge::{parse_verdict, Verdict};
pub use playbook::{Playbook, PlaybookSet, PlaybookSource};
pub use verifier::Verifier;
