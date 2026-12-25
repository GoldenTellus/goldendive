//! OpenSkydive plan/step DSL -> `gd-core` ActionPlan/Step/PlanGroup mapping.
//!
//! Source: OpenSkydive@d4d9796d (v0.1.53) `src/tools.js` (`act`/`act_together` schemas),
//! `src/agent/together.js` (`togetherPlans`), `src/engine.js` (`plan`/`act`/`until`),
//! `src/stepargs.js`, `src/keyrepeat.js`, `src/capture-token.js`, `src/shift.js`.
//! License: MIT. Rewritten as semantics-preserving Rust for the unified IR; non-1:1 shapes
//! return structured `MappingError` classes instead of silent approximations.

use serde_json::Value;

use crate::adapter::{MappingClass, MappingError};
use crate::coords::FrameDims;
use crate::ir::FrameRef;

/// Context supplied by the caller/executor for coordinate and snapshot validation.
#[derive(Debug, Clone, Default)]
pub struct OpenSkydiveContext<'a> {
    /// Current frame reference (dimensions/capture/seq) for pixel bounds and freshness.
    pub frame: Option<FrameRef>,
    /// Optional snapshot/capture id from `observe` (same as plan `capture_id` when present).
    pub capture_id: Option<String>,
    /// Executor's latest capture id; a mismatch fails as stale (fail closed).
    pub current_capture_id: Option<String>,
    /// Current AX tree text for string element targets (ID/name lookup, upstream `findElement`).
    pub ax_dump: Option<&'a str>,
}

/// Public context for mapping one OpenSkydive step object.
#[derive(Debug, Clone, Default)]
pub struct OpenSkydiveStepContext<'a> {
    pub expected_capture: Option<String>,
    pub current_capture: Option<String>,
    pub ax_dump: Option<&'a str>,
    pub dims: Option<FrameDims>,
}

pub(crate) type MapCtx<'a> = OpenSkydiveStepContext<'a>;

impl OpenSkydiveStepContext<'_> {
    pub(crate) fn snapshot_id(&self) -> String {
        self.expected_capture
            .clone()
            .or_else(|| self.current_capture.clone())
            .unwrap_or_else(|| "ax".into())
    }
}

mod condition;
mod frame;
mod group;
mod plan;
mod steps;
mod target;

pub use group::group_from_value;
pub use plan::plan_from_value;
pub use steps::step_from_value;
pub(crate) use target::parse_point;
pub(crate) use target::parse_target;

pub(crate) fn err(
    class: MappingClass,
    index: Option<usize>,
    field: Option<&str>,
    reason: impl Into<String>,
) -> MappingError {
    MappingError::structured(class, index, field, reason)
}

pub(crate) const PLAN_KEYS: &[&str] = &[
    "app",
    "steps",
    "until",
    "timeout_ms",
    "screenshot",
    "static_layout",
    "state",
    "max_width",
    "capture_id",
    "window",
];

pub(crate) fn non_empty_str(value: &Value) -> Option<&str> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

pub fn parse_capture_token(value: &str) -> Option<(String, u32)> {
    let (capture, index) = value.trim().split_once(':')?;
    let digits = capture.strip_prefix('c')?;
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if index.is_empty() || !index.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let index = index.parse::<u32>().ok()?;
    Some((capture.to_string(), index))
}

pub fn format_capture_token(capture_id: &str, index: u32) -> String {
    format!("{capture_id}:{index}")
}

pub(crate) fn check_token_fresh(
    token_capture: &str,
    map: &MapCtx<'_>,
    index: Option<usize>,
    raw: &str,
) -> Result<(), MappingError> {
    if let Some(expected) = &map.expected_capture {
        if expected != token_capture {
            return Err(err(
                MappingClass::Snapshot,
                index,
                Some("capture_id"),
                format!("capture_id \"{expected}\" conflicts with token \"{raw}\""),
            ));
        }
    }
    if let Some(current) = &map.current_capture {
        if current != token_capture {
            return Err(err(
                MappingClass::Snapshot,
                index,
                Some("capture_id"),
                format!(
                    "stale snapshot target \"{raw}\": capture_id \"{token_capture}\" does not match current \"{current}\"; observe again"
                ),
            ));
        }
    }
    Ok(())
}
