use serde_json::Value;

use super::{action_result, is_effect, text, truthy, ActionResult, EFFECTS};
use crate::ir::ActionEffect;

fn has_key(step: &Value, key: &str) -> bool {
    step.as_object().is_some_and(|o| o.contains_key(key))
}

fn note_text(note: Option<&str>) -> Option<String> {
    note.filter(|n| !n.is_empty()).map(str::to_string)
}

/// Classify a succeeded step from its step object, note and optional executor ActionResult.
pub fn result_for_step(
    step: &Value,
    note: Option<&str>,
    exec: Option<&ActionResult>,
) -> ActionResult {
    if truthy(step.get("wait")) {
        let mut r = action_result(ActionEffect::Confirmed);
        r.route = Some("wait".into());
        r.evidence = note_text(note);
        return r;
    }
    if let Some(exec) = exec {
        if EFFECTS.contains(&exec.effect) {
            return exec.clone();
        }
    }
    if has_key(step, "quit") {
        let running = note.is_some_and(|n| n.to_ascii_lowercase().contains("still running"));
        let mut r = action_result(if running {
            ActionEffect::Partial
        } else {
            ActionEffect::Confirmed
        });
        r.route = Some("quit".into());
        r.evidence = note_text(note);
        if running {
            r.hint = Some("app may have a confirmation dialog open; observe it".into());
        }
        return r;
    }
    for (keys, route) in [
        (&["draw"][..], "front-mouse"),
        (
            &["fill", "write", "chart", "note", "icon"][..],
            "excel-script",
        ),
        (&["shift", "jianying"][..], "closed-loop"),
    ] {
        if keys.iter().any(|k| has_key(step, k)) {
            let mut r = action_result(ActionEffect::Confirmed);
            r.route = Some(route.into());
            r.evidence = note_text(note);
            return r;
        }
    }
    if has_key(step, "locate_click") {
        let mut r = action_result(ActionEffect::Unverifiable);
        r.route = Some(
            exec.and_then(|e| e.route.clone())
                .unwrap_or_else(|| "vision".into()),
        );
        r.evidence = note_text(note);
        return r;
    }
    let mut r = action_result(ActionEffect::Unverifiable);
    r.route = exec.and_then(|e| e.route.clone());
    r
}

/// Turn a step's ActionResult into the planner-facing note (`stepNote`).
pub fn step_note(effect: &Value, note: &str) -> Option<String> {
    let e_text = effect.get("evidence").and_then(Value::as_str);
    let hint = effect.get("hint").and_then(Value::as_str);
    let eff = effect.get("effect").and_then(Value::as_str);
    if eff == Some("suspected_noop") {
        if let Some(ev) = e_text {
            let hint = hint.map(|h| format!(" ({h})")).unwrap_or_default();
            return Some(format!("{note}, but it had no effect: {ev}{hint}"));
        }
    }
    if eff == Some("confirmed") {
        if let Some(ev) = e_text {
            if ev.starts_with("chose the menu item") {
                return Some(format!("{note}: {ev}"));
            }
        }
    }
    Some(note.to_string())
}

/// Roll up per-effect values into one plan-level effect (upstream precedence).
pub fn summarize_effects(effects: &[Value]) -> ActionEffect {
    let mut seen = Vec::new();
    for e in effects {
        if let Some(eff) = e.get("effect").and_then(is_effect) {
            seen.push(eff);
        }
    }
    if seen.is_empty() {
        return ActionEffect::Confirmed;
    }
    for target in [
        ActionEffect::Refused,
        ActionEffect::Partial,
        ActionEffect::SuspectedNoop,
        ActionEffect::Confirmed,
    ] {
        if seen.contains(&target) {
            return target;
        }
    }
    ActionEffect::Unverifiable
}

fn contains_ci(haystack: &str, needle: &str) -> bool {
    haystack
        .to_ascii_lowercase()
        .contains(&needle.to_ascii_lowercase())
}

fn hint_for_error(msg: &str) -> Option<String> {
    let pairs = [
        (
            "needs-focus",
            "target requires foreground focus or an accessible control",
        ),
        (
            "permission",
            "grant the required OS permission in goldendive onboarding/settings",
        ),
        ("screen-locked", "unlock the desktop session before acting"),
        (
            "nothing changed",
            "check that the intended tool or control is active via observe",
        ),
        (
            "not met in ",
            "observe the app to inspect current state before retrying",
        ),
    ];
    pairs
        .iter()
        .find(|(needle, _)| contains_ci(msg, needle))
        .map(|(_, hint)| (*hint).to_string())
}

/// Classify a failed step from its error message/object.
pub fn result_for_error(err: &Value, refused: bool, aborted: bool) -> ActionResult {
    let msg = err
        .get("message")
        .and_then(|v| text(Some(v)))
        .or_else(|| text(Some(err)))
        .unwrap_or_default();
    let refused_words = [
        "needs-focus",
        "permission",
        "screen-locked",
        "high-risk",
        "refused",
        "not opened",
    ];
    if refused || refused_words.iter().any(|w| contains_ci(&msg, w)) {
        let mut r = action_result(ActionEffect::Refused);
        r.evidence = Some(msg.clone());
        r.hint = hint_for_error(&msg);
        return r;
    }
    let partial_words = ["interrupted after ", "partial/corrupted", "landed partial"];
    if aborted || partial_words.iter().any(|w| contains_ci(&msg, w)) {
        let mut r = action_result(ActionEffect::Partial);
        r.evidence = Some(msg);
        r.hint = Some("observe the app before retrying so partial input is not duplicated".into());
        return r;
    }
    let noop = ["nothing changed", "did not accept", "no change"]
        .iter()
        .any(|w| contains_ci(&msg, w))
        || (contains_ci(&msg, "not met in ") && contains_ci(&msg, " ms"));
    if noop {
        let mut r = action_result(ActionEffect::SuspectedNoop);
        r.evidence = Some(msg.clone());
        r.hint = hint_for_error(&msg);
        return r;
    }
    let mut r = action_result(ActionEffect::Unverifiable);
    r.evidence = Some(msg);
    r
}
