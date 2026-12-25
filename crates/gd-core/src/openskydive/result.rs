//! OpenSkydive plan result/event receipts -> 5-state `Receipt`/`PlanOutcome` mapping.
//!
//! Source: OpenSkydive@d4d9796d `src/engine.js` (`plan` result shape) and
//! `src/action-result.js` (`resultForError`, `summarizeEffects`). License: MIT.

use serde_json::{json, Value};

use crate::action_result::result_for_error;
use crate::adapter::MappingError;
use crate::engine::PlanOutcome;
use crate::ir::{ActionEffect, ActionPlan, Receipt};

use crate::openskydive::effect::{err, parse_effect, summarize_upstream_effects};

/// Upstream plan result plus preserved capture id / timing / failed metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenSkydiveOutcome {
    pub outcome: PlanOutcome,
    pub capture_id: Option<String>,
    pub timing: Option<Value>,
    pub failed: Option<Value>,
}

fn event_evidence(event: &Value) -> Option<Value> {
    if let Some(value) = event.get("evidence").filter(|v| !v.is_null()) {
        return Some(value.clone());
    }
    event
        .get("note")
        .and_then(Value::as_str)
        .map(|note| Value::String(note.to_string()))
}

fn failure_code(effect: ActionEffect, aborted: bool, message: &str) -> String {
    if aborted {
        "aborted".into()
    } else if message.contains("not met in ") {
        "wait_timeout".into()
    } else {
        match effect {
            ActionEffect::Refused => "refused".into(),
            ActionEffect::Partial => "partial".into(),
            ActionEffect::SuspectedNoop => "suspected_noop".into(),
            _ => "failed".into(),
        }
    }
}

/// Map an upstream `Engine.plan` result object into receipts + aggregate effect.
pub fn outcome_from_result(
    plan: &ActionPlan,
    value: &Value,
) -> Result<OpenSkydiveOutcome, MappingError> {
    let object = value
        .as_object()
        .ok_or_else(|| err(None, None, "OpenSkydive result must be an object"))?;
    let ok = object
        .get("ok")
        .and_then(Value::as_bool)
        .ok_or_else(|| err(None, Some("ok"), "result.ok must be a boolean"))?;
    let events = object
        .get("events")
        .and_then(Value::as_array)
        .ok_or_else(|| err(None, Some("events"), "result.events must be an array"))?;
    let failed = object.get("failed").filter(|v| !v.is_null());
    let failed_index = match failed {
        Some(failed) => {
            let failed_obj = failed
                .as_object()
                .ok_or_else(|| err(None, Some("failed"), "result.failed must be an object"))?;
            let index =
                failed_obj.get("i").and_then(Value::as_u64).ok_or_else(|| {
                    err(None, Some("failed.i"), "result.failed.i must be an index")
                })? as usize;
            let error = failed_obj
                .get("error")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    err(
                        None,
                        Some("failed.error"),
                        "result.failed.error must be a string",
                    )
                })?;
            if error.trim().is_empty() {
                return Err(err(
                    None,
                    Some("failed.error"),
                    "result.failed.error must not be empty",
                ));
            }
            Some(index)
        }
        None => None,
    };
    let failed_obj = failed.and_then(Value::as_object);
    let failed_aborted = failed_obj
        .map(|f| f.get("aborted").and_then(Value::as_bool).unwrap_or(false))
        .unwrap_or(false);
    let failed_error = failed_obj
        .and_then(|f| f.get("error"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let synthetic_until = usize::from(plan.until.is_some());
    let max_index = plan.steps.len() + synthetic_until;
    if ok && failed.is_some() {
        return Err(err(
            None,
            Some("ok"),
            "result.ok is true but result.failed is present",
        ));
    }
    if !ok && failed.is_none() {
        return Err(err(
            None,
            Some("ok"),
            "result.ok is false but result.failed is missing",
        ));
    }
    let mut receipts = Vec::with_capacity(events.len());
    let mut has_failed_event = false;
    for (event_pos, event) in events.iter().enumerate() {
        let event_obj = event.as_object().ok_or_else(|| {
            err(
                Some(event_pos),
                Some("events"),
                "each event must be an object",
            )
        })?;
        let index = event_obj.get("i").and_then(Value::as_u64).ok_or_else(|| {
            err(
                Some(event_pos),
                Some("events.i"),
                "each event needs an integer index i",
            )
        })? as usize;
        if index >= max_index {
            return Err(err(
                Some(index),
                Some("events.i"),
                format!(
                    "event index {index} is outside the plan ({} steps{})",
                    plan.steps.len(),
                    if plan.until.is_some() { " + until" } else { "" }
                ),
            ));
        }
        let is_failed = failed_index == Some(index);
        if is_failed {
            has_failed_event = true;
        }
        let effect = parse_effect(
            event_obj.get("effect").unwrap_or(&Value::Null),
            Some(index),
            "events.effect",
        )?;
        let step_id = if index < plan.steps.len() {
            plan.steps[index].step_id.clone()
        } else {
            "until".to_string()
        };
        if is_failed {
            let classified = result_for_error(&json!(failed_error), false, failed_aborted);
            if classified.effect != effect {
                return Err(err(
                    Some(index),
                    Some("events.effect"),
                    format!(
                        "failed event effect '{}' does not match error classification '{}'",
                        crate::action_result::effect_name(effect),
                        crate::action_result::effect_name(classified.effect)
                    ),
                ));
            }
        }
        let route = event_obj
            .get("route")
            .and_then(Value::as_str)
            .map(str::to_string);
        let hint = event_obj
            .get("hint")
            .and_then(Value::as_str)
            .map(str::to_string);
        let ok_event = !is_failed && effect != ActionEffect::Refused;
        let error_code = if is_failed {
            Some(failure_code(effect, failed_aborted, failed_error))
        } else if effect == ActionEffect::Refused {
            Some("refused".into())
        } else {
            None
        };
        let receipt = Receipt {
            plan_id: plan.plan_id.clone(),
            step_id: Some(step_id),
            cmd_id: None,
            ok: ok_event,
            effect,
            route,
            evidence: event_evidence(event),
            hint,
            error_code,
            at: None,
        };
        receipts.push(receipt);
    }
    if let Some(index) = failed_index {
        if !has_failed_event {
            return Err(err(
                Some(index),
                Some("failed.i"),
                "result.failed.i has no matching event",
            ));
        }
    }
    let declared = parse_effect(object.get("effect").unwrap_or(&Value::Null), None, "effect")?;
    let expected = summarize_upstream_effects(&receipts);
    if declared != expected {
        return Err(err(
            None,
            Some("effect"),
            format!(
                "result effect '{}' does not match per-event rollup '{}'",
                crate::action_result::effect_name(declared),
                crate::action_result::effect_name(expected)
            ),
        ));
    }
    let timed_out = object
        .get("timed_out")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| {
            failed_index == Some(plan.steps.len())
                && plan.until.is_some()
                && failed_error.contains("not met in ")
        });
    let aborted = failed_aborted
        || object
            .get("aborted")
            .and_then(Value::as_bool)
            .unwrap_or(false);
    let capture_id = object
        .get("capture_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(str::to_string);
    let steps_run = receipts.iter().filter(|r| r.step_id.is_some()).count();
    Ok(OpenSkydiveOutcome {
        outcome: PlanOutcome {
            receipts,
            effect: expected,
            timed_out,
            aborted,
            steps_run,
            events: Vec::new(),
        },
        capture_id,
        timing: object.get("timing").cloned(),
        failed: object.get("failed").cloned(),
    })
}
