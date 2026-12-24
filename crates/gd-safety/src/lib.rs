//! goldendive SafetyGate (Phase 1 initial implementation).
//!
//! Layering follows `docs/scope.md` B-01/B-02:
//! hard deny -> must confirm -> risk decider -> dangerous-name floor.
//! Rule tables cover a curated StarDive parity subset (`tests/fixtures/safety_parity.json`).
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
    fast_name_ok, floor_confirms, hard_deny, is_mutating, must_confirm, plain_line,
    readonly_allows, return_may_send, risky, FastPathInput, TYPED_LINE_CAP, TYPE_TEXT_CAP,
};
pub use types::{
    DeciderOutcome, Decision, FieldInfo, GateContext, Layer, LocalDecider, Platform, RiskDecider,
    Verdict, RISK_THRESHOLD,
};
