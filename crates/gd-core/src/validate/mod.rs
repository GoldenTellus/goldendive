//! Step validation, SafetyGate input construction, egress checks and secret extraction.
//!
//! Validation is explicit: units, modifier lists, gesture fields and draw polylines are checked at
//! the IR boundary instead of silently approximated.

use serde_json::Value;

use crate::executor::{CoreError, CoreResult};
use crate::ir::{Step, Target};
use crate::validate::args::{check_args_timeout_ms, check_timeout_ms, finite_number};

mod args;
mod gates;
mod secrets;

pub(crate) use args::parse_timeout_ms_value;
pub use args::{
    check_modifiers, check_polylines, condition_from_args, condition_from_json, condition_to_json,
    MAX_DRAW_POINTS, MAX_HOLD_MS, MAX_KEY_REPEAT, MAX_SCROLL_PAGES,
};
pub use gates::{
    check_egress, evaluate_safety, mutating, safety_context, safety_line, step_summary,
};
pub use secrets::{is_secret_op, is_secret_step, secret_request};

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::new("invalid_args", message)
}

fn validate_target(step: &Step) -> CoreResult<()> {
    match &step.target {
        Some(Target::Element { snapshot_id, .. }) if snapshot_id.trim().is_empty() => {
            Err(invalid("element target requires a non-empty snapshot_id"))
        }
        Some(Target::App { app }) if app.trim().is_empty() => {
            Err(invalid("app target requires a non-empty app name"))
        }
        Some(Target::Secret { site, .. }) if site.trim().is_empty() => {
            Err(invalid("secret target requires a non-empty site"))
        }
        _ => Ok(()),
    }
}

/// Validate step arguments before any executor call. Returns `invalid_args` on misuse.
pub fn validate_step(step: &Step) -> CoreResult<()> {
    if step.op.trim().is_empty() {
        return Err(invalid("step op must not be empty"));
    }
    validate_target(step)?;
    if let Some(timeout_ms) = step.timeout_ms {
        check_timeout_ms(timeout_ms).map_err(invalid)?;
    }
    let args = &step.args;
    if args.is_null() {
        if is_secret_step(step) {
            return Err(invalid("secret.fill requires a site"));
        }
        if step.op == "wait.condition" {
            return Err(invalid("wait.condition requires a condition"));
        }
        return Ok(());
    }
    let object = args
        .as_object()
        .ok_or_else(|| invalid("step args must be an object or null"))?;
    check_args_timeout_ms(object).map_err(invalid)?;
    if let Some(hold) = object.get("hold_ms") {
        let value = finite_number(hold)
            .ok_or_else(|| invalid("hold_ms must be a number from 0 to 5000"))?;
        if !(0.0..=MAX_HOLD_MS).contains(&value) {
            return Err(invalid("hold_ms must be 0-5000"));
        }
    }
    if let Some(count) = object.get("count") {
        let value = count
            .as_u64()
            .ok_or_else(|| invalid("count must be 1 or 2"))?;
        if !(1..=2).contains(&value) {
            return Err(invalid("count must be 1 or 2"));
        }
    }
    if let Some(modifiers) = object.get("modifiers") {
        check_modifiers(modifiers).map_err(invalid)?;
    }
    if let Some(option) = object.get("option") {
        if option.as_str().map(str::trim).is_none_or(str::is_empty) {
            return Err(invalid("option must be a non-empty menu item title"));
        }
        if matches!(
            step.target,
            Some(Target::Point { .. }) | Some(Target::Region { .. })
        ) {
            return Err(invalid(
                "option takes an element index of a pop-up or menu button, not coordinates",
            ));
        }
    }
    if let Some(repeat) = object.get("repeat") {
        let value = repeat
            .as_u64()
            .ok_or_else(|| invalid("repeat must be a whole number from 1 to 200"))?;
        if !(1..=MAX_KEY_REPEAT).contains(&value) {
            return Err(invalid("repeat must be a whole number from 1 to 200"));
        }
    }
    if let Some(direction) = object.get("direction") {
        let direction = direction
            .as_str()
            .ok_or_else(|| invalid("scroll direction must be up, down, left or right"))?;
        if !matches!(direction, "up" | "down" | "left" | "right") {
            return Err(invalid("scroll direction must be up, down, left or right"));
        }
        let pages = object
            .get("pages")
            .and_then(finite_number)
            .ok_or_else(|| invalid("scroll direction requires pages (explicit unit)"))?;
        if !(pages > 0.0 && pages <= MAX_SCROLL_PAGES) {
            return Err(invalid("scroll pages must be > 0 and <= 1000"));
        }
    } else if object.contains_key("pages") {
        return Err(invalid("scroll pages requires direction"));
    }
    if let Some(unit) = object.get("unit") {
        let unit = unit
            .as_str()
            .ok_or_else(|| invalid("unit must be a string"))?;
        if !matches!(unit, "pages" | "pixels" | "ms") {
            return Err(invalid(format!("unsupported unit '{unit}'")));
        }
    }
    match step.op.as_str() {
        "wait.duration" => {
            let ms = object
                .get("ms")
                .or_else(|| object.get("duration_ms"))
                .and_then(finite_number)
                .ok_or_else(|| invalid("wait.duration requires ms (milliseconds)"))?;
            if ms < 0.0 {
                return Err(invalid("wait.duration ms must be non-negative"));
            }
            if object.contains_key("condition") {
                return Err(invalid("wait.duration must not also carry a condition"));
            }
        }
        "wait.condition" => {
            if condition_from_args(args).is_none() {
                return Err(invalid(
                    "wait.condition requires exactly one of ax_contains/ax_absent/screen_changed/vision",
                ));
            }
        }
        "canvas.draw" | "canvas.strokes" => {
            let polylines = object
                .get("polylines")
                .or_else(|| object.get("draw"))
                .or_else(|| object.get("strokes"))
                .ok_or_else(|| invalid("draw step requires polylines"))?;
            check_polylines(polylines).map_err(invalid)?;
        }
        _ => {}
    }
    if is_secret_step(step) {
        if secret_request(step).is_none() {
            return Err(invalid("secret.fill requires a non-empty site"));
        }
        for key in ["password", "secret", "value", "plaintext"] {
            if object.contains_key(key) {
                return Err(invalid(
                    "plaintext secret must not be supplied in step args; use Target::Secret",
                ));
            }
        }
    }
    if step.op == "text.type" {
        if let Some(text) = object.get("text") {
            if !text.is_string() {
                return Err(invalid("text.type requires a string text"));
            }
        }
        if let Some(to) = object.get("to") {
            if to.as_str().map(str::trim).is_none_or(str::is_empty) {
                return Err(invalid("text.type to must be a non-empty chat name"));
            }
        }
    }
    if step.op == "key.chord" {
        if let Some(keys) = object.get("keys") {
            let valid = keys
                .as_array()
                .is_some_and(|k| !k.is_empty() && k.iter().all(|v| v.is_string()));
            if !valid {
                return Err(invalid(
                    "key.chord keys must be a non-empty list of strings",
                ));
            }
        } else if object
            .get("key")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        {
            return Err(invalid("key.chord requires keys or key"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
