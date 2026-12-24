//! goldendive SafetyGate (Phase 1 initial implementation).
//!
//! Layering follows `docs/scope.md` B-01/B-02:
//! hard deny -> must confirm -> risk decider -> dangerous-name floor.
//! The rule tables are an initial subset; full StarDive parity fixtures land separately.
#![forbid(unsafe_code)]

pub mod approval;
pub mod egress;
pub mod gate;
pub mod rules;
pub mod types;

pub use approval::{Approval, ConfirmDecision, ConfirmRequest, DenyAllApproval};
pub use egress::{Caller, EgressDeny, EgressPolicy};
pub use gate::{evaluate, ordered_verdict, typed_line_verdict, SafetyGate};
pub use rules::{
    floor_confirms, hard_deny, is_mutating, must_confirm, readonly_allows, FastPathInput,
};
pub use types::{
    DeciderOutcome, Decision, FieldInfo, GateContext, Layer, LocalDecider, Platform, RiskDecider,
    Verdict, RISK_THRESHOLD,
};
