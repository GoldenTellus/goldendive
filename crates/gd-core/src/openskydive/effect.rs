//! 5-state effect parsing and upstream rollup precedence (OpenSkydive action-result.js, MIT).
use serde_json::Value;

use crate::adapter::{MappingClass, MappingError};
use crate::ir::{ActionEffect, Receipt};

pub(crate) fn err(
    index: Option<usize>,
    field: Option<&str>,
    reason: impl Into<String>,
) -> MappingError {
    MappingError::structured(MappingClass::Receipt, index, field, reason)
}

/// Upstream `summarizeEffects` precedence (refused > partial > suspected_noop > confirmed >
/// unverifiable; empty events -> confirmed).
pub fn summarize_upstream_effects(receipts: &[Receipt]) -> ActionEffect {
    if receipts.is_empty() {
        return ActionEffect::Confirmed;
    }
    for target in [
        ActionEffect::Refused,
        ActionEffect::Partial,
        ActionEffect::SuspectedNoop,
        ActionEffect::Confirmed,
    ] {
        if receipts.iter().any(|r| r.effect == target) {
            return target;
        }
    }
    ActionEffect::Unverifiable
}

/// Parse one of the five effect names (strict; unknown effects are rejected).
pub fn parse_effect(
    value: &Value,
    index: Option<usize>,
    field: &str,
) -> Result<ActionEffect, MappingError> {
    let text = value
        .as_str()
        .ok_or_else(|| err(index, Some(field), "effect must be a 5-state string"))?;
    match text {
        "confirmed" => Ok(ActionEffect::Confirmed),
        "partial" => Ok(ActionEffect::Partial),
        "unverifiable" => Ok(ActionEffect::Unverifiable),
        "suspected_noop" => Ok(ActionEffect::SuspectedNoop),
        "refused" => Ok(ActionEffect::Refused),
        other => Err(err(
            index,
            Some(field),
            format!("unknown effect '{other}'; expected confirmed|partial|unverifiable|suspected_noop|refused"),
        )),
    }
}
