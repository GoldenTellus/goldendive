//! Argument validators, condition parsing and explicit unit/polyline checks.
use serde_json::{json, Map, Value};

use crate::ir::Condition;

pub const MAX_DRAW_POINTS: usize = 8000;
pub const MAX_KEY_REPEAT: u64 = 200;
pub const MAX_HOLD_MS: f64 = 5000.0;
pub const MAX_SCROLL_PAGES: f64 = 1000.0;
/// Per-step `timeout_ms` bounds: override plan waits (default 8000) without unbounded hangs.
pub const MIN_TIMEOUT_MS: u64 = 1;
pub const MAX_TIMEOUT_MS: u64 = 600_000;

pub(crate) fn finite_number(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.is_finite())
}

/// Validate a JSON `timeout_ms` value: a whole number of milliseconds in `1..=600_000`.
pub(crate) fn parse_timeout_ms_value(value: &Value) -> Result<u64, String> {
    let number = value
        .as_f64()
        .filter(|n| n.is_finite() && n.fract() == 0.0 && *n <= u64::MAX as f64)
        .ok_or_else(|| "timeout_ms must be a whole number of milliseconds".to_string())?;
    if !(MIN_TIMEOUT_MS as f64..=MAX_TIMEOUT_MS as f64).contains(&number) {
        return Err(format!(
            "timeout_ms must be a whole number from {MIN_TIMEOUT_MS} to {MAX_TIMEOUT_MS} milliseconds"
        ));
    }
    Ok(number as u64)
}

/// Validate the typed `Step::timeout_ms` field with the same bounds as JSON mapping.
pub(crate) fn check_timeout_ms(timeout_ms: u64) -> Result<(), String> {
    if (MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS).contains(&timeout_ms) {
        Ok(())
    } else {
        Err(format!(
            "timeout_ms must be from {MIN_TIMEOUT_MS} to {MAX_TIMEOUT_MS} milliseconds"
        ))
    }
}

/// Validate an optional `args.timeout_ms` (null is treated as absent, matching adapters).
pub(crate) fn check_args_timeout_ms(args: &Map<String, Value>) -> Result<(), String> {
    match args.get("timeout_ms").filter(|value| !value.is_null()) {
        Some(value) => parse_timeout_ms_value(value).map(|_| ()),
        None => Ok(()),
    }
}

pub fn check_modifiers(value: &Value) -> Result<(), String> {
    let list = value
        .as_array()
        .ok_or_else(|| "modifiers must be a list of cmd, shift, alt, ctrl".to_string())?;
    for item in list {
        let text = item
            .as_str()
            .ok_or_else(|| "modifiers must contain strings".to_string())?;
        if !matches!(
            text.to_ascii_lowercase().as_str(),
            "cmd"
                | "command"
                | "super"
                | "meta"
                | "shift"
                | "alt"
                | "option"
                | "opt"
                | "ctrl"
                | "control"
        ) {
            return Err(format!("unsupported modifier '{text}'"));
        }
    }
    Ok(())
}

/// Validate draw/strokes polylines: at least one line, >=2 points, finite [x, y], <=8000 points.
pub fn check_polylines(value: &Value) -> Result<(), String> {
    let lines = value
        .as_array()
        .ok_or_else(|| "needs polylines [[[x, y], ...], ...]".to_string())?;
    let mut total = 0usize;
    let mut usable = 0usize;
    for line in lines {
        let Some(points) = line.as_array() else {
            return Err("each polyline must be an array of [x, y] points".into());
        };
        if points.len() <= 1 {
            continue;
        }
        for point in points {
            let Some(pair) = point.as_array().filter(|p| p.len() == 2) else {
                return Err("each point must be [x, y]".into());
            };
            if finite_number(&pair[0]).is_none() || finite_number(&pair[1]).is_none() {
                return Err("each point coordinate must be a finite number".into());
            }
        }
        total += points.len();
        usable += 1;
    }
    if usable == 0 {
        return Err("needs at least one polyline with two or more [x, y] points".into());
    }
    if total > MAX_DRAW_POINTS {
        return Err(format!(
            "draw takes at most {MAX_DRAW_POINTS} points per step"
        ));
    }
    Ok(())
}

/// Parse an OpenSkydive `until`/wait condition object (exactly one condition key).
pub fn condition_from_json(value: &Value) -> Option<Condition> {
    if let Some(text) = value.as_str() {
        return matches!(text, "screen_changed" | "screenChanged")
            .then_some(Condition::ScreenChanged);
    }
    let object = value.as_object()?;
    let mut found: Option<Condition> = None;
    for (key, raw) in object {
        let condition = match key.as_str() {
            "ax_contains" | "AxContains" => {
                raw.as_str().map(|s| Condition::AxContains(s.to_string()))
            }
            "ax_absent" | "AxAbsent" => raw.as_str().map(|s| Condition::AxAbsent(s.to_string())),
            "screen_changed" | "ScreenChanged" => {
                (raw.as_bool() == Some(true)).then_some(Condition::ScreenChanged)
            }
            "vision" | "Vision" => raw.as_str().map(|s| Condition::Vision(s.to_string())),
            _ => continue,
        }?;
        if found.is_some() {
            return None;
        }
        found = Some(condition);
    }
    found
}

/// Extract a wait condition from `wait.condition` step args.
pub fn condition_from_args(args: &Value) -> Option<Condition> {
    let object = args.as_object()?;
    if let Some(condition) = object.get("condition") {
        return condition_from_json(condition);
    }
    let mut filtered = Map::new();
    for (key, value) in object {
        if !matches!(key.as_str(), "timeout_ms" | "timeout") {
            filtered.insert(key.clone(), value.clone());
        }
    }
    (!filtered.is_empty())
        .then(|| condition_from_json(&Value::Object(filtered)))
        .flatten()
}

/// Serialize a condition into the OpenSkydive JSON shape.
pub fn condition_to_json(condition: &Condition) -> Value {
    match condition {
        Condition::AxContains(text) => json!({"ax_contains": text}),
        Condition::AxAbsent(text) => json!({"ax_absent": text}),
        Condition::ScreenChanged => json!({"screen_changed": true}),
        Condition::Vision(question) => json!({"vision": question}),
    }
}
