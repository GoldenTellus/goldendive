use serde_json::Value;

use crate::line::types::Command;

use super::super::syntax::quote;
use super::{base_verb, truthy};

fn show(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Canonical text of a draw line (what the client parses).
pub(crate) fn format_line(cmd: &Command) -> String {
    let a = &cmd.args;
    let verb = base_verb(&cmd.verb);
    let get = |k: &str| a.get(k).map(show).unwrap_or_default();
    let mut parts = vec![verb.to_string()];
    if verb == "step" {
        parts.push(get("n"));
    }
    if a.get("el").is_some() {
        parts.push(format!("#{}", get("el")));
    } else if matches!(verb, "box" | "highlight" | "ellipse" | "erase") && a.get("w").is_some() {
        for k in ["x", "y", "w", "h"] {
            parts.push(get(k));
        }
    } else if verb == "circle" {
        for k in ["x", "y", "r"] {
            parts.push(get(k));
        }
    } else if verb == "line" || verb == "arrow" {
        for k in ["x1", "y1", "x2", "y2"] {
            parts.push(get(k));
        }
    } else if verb == "stroke" {
        for p in a.get("pts").and_then(Value::as_array).into_iter().flatten() {
            for v in p.as_array().into_iter().flatten() {
                parts.push(show(v));
            }
        }
    } else if verb == "pen" || verb == "marker" {
        parts.push(get("x"));
        parts.push(get("y"));
        for m in a
            .get("moves")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            for v in m.as_array().into_iter().flatten() {
                parts.push(show(v));
            }
        }
    } else if a.get("x").is_some() {
        parts.push(get("x"));
        parts.push(get("y"));
    }
    for key in ["label", "text"] {
        if truthy(a.get(key)) {
            parts.push(quote(&get(key)));
        }
    }
    if a.get("id").is_some() {
        parts.push(format!("@{}", get("id")));
    }
    for key in ["color", "icon", "width", "speed"] {
        if a.get(key).is_some() {
            parts.push(format!("{key}={}", get(key)));
        }
    }
    if truthy(a.get("straight")) {
        parts.push("straight".into());
    }
    if truthy(a.get("keep")) {
        parts.push("keep".into());
    }
    parts.join(" ")
}
