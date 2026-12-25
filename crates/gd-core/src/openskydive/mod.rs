//! OpenSkydive step DSL -> Action IR adapter and result mapping (ADR-0005).
//!
//! Provenance: semantics ported from OpenSkydive v0.1.53 (`d4d9796d`, MIT):
//! - `src/tools.js` (`act` / `act_together` input schemas)
//! - `src/agent/together.js` (`togetherPlans` cursor handling)
//! - `src/engine.js` (`plan`, `act`, `until`, `scrollPages`, `typeText`, `preLock`)
//! - `src/stepargs.js`, `src/executor/axframe.js` (element lookup, modifiers, polylines)
//! - `src/keyrepeat.js` (repeat 1-200), `src/capture-token.js` (`c7:17`, freshness)
//! - `src/action-result.js` (5-state results/errors/rollup)
//!
//! Rewritten in Rust for `gd-core`; not copied verbatim.
//!
//! Non-1:1 semantics (coordinate spaces, stateful gestures, units, draw targets, missing verbs,
//! receipts) return structured `MappingClass` errors instead of silently approximating.

pub mod ax;
mod effect;
mod mapping;
mod result;

pub use ax::{ax_elements, find_element, AxElement};
pub use effect::{parse_effect, summarize_upstream_effects};
pub use mapping::{
    format_capture_token, group_from_value, parse_capture_token, plan_from_value, step_from_value,
    OpenSkydiveContext, OpenSkydiveStepContext,
};
pub use result::{outcome_from_result, OpenSkydiveOutcome};
