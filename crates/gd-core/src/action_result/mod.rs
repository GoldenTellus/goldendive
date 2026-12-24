//! ActionResult 5-state normalization ported from OpenSkydive `src/action-result.js`
//! (MIT, d4d9796d); used by gd-ref `action.normalize` and IR/wire adapters.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ir::ActionEffect;

pub const EFFECTS: [ActionEffect; 5] = [
    ActionEffect::Confirmed,
    ActionEffect::Partial,
    ActionEffect::Unverifiable,
    ActionEffect::SuspectedNoop,
    ActionEffect::Refused,
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionResult {
    pub effect: ActionEffect,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

fn is_effect(value: &Value) -> Option<ActionEffect> {
    let s = value.as_str()?;
    EFFECTS.iter().copied().find(|e| effect_name(*e) == s)
}

pub fn effect_name(effect: ActionEffect) -> &'static str {
    match effect {
        ActionEffect::Confirmed => "confirmed",
        ActionEffect::Partial => "partial",
        ActionEffect::Unverifiable => "unverifiable",
        ActionEffect::SuspectedNoop => "suspected_noop",
        ActionEffect::Refused => "refused",
    }
}

pub fn action_result(effect: ActionEffect) -> ActionResult {
    ActionResult {
        effect,
        route: None,
        evidence: None,
        hint: None,
    }
}

fn text(v: Option<&Value>) -> Option<String> {
    match v {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Bool(b)) => Some(b.to_string()),
        Some(Value::Number(n)) => Some(n.to_string()),
        Some(Value::Array(_)) => Some("[object Array]".into()),
        Some(Value::Object(_)) => Some("[object Object]".into()),
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(_)) | Some(Value::Object(_)) => true,
    }
}

fn with_route(mut r: ActionResult, route: Option<String>) -> ActionResult {
    if let Some(route) = route {
        r.route = Some(route);
    }
    r
}

/// Normalize a native helper reply (legacy fields supported) into an ActionResult.
pub fn from_helper_reply(op: &str, reply: &Value) -> ActionResult {
    let route = text(reply.get("route"))
        .or_else(|| truthy(reply.get("focusTaken")).then(|| "brief-focus".to_string()));
    if let Some(effect) = is_effect(reply.get("effect").unwrap_or(&Value::Null)) {
        let mut r = action_result(effect);
        r.route = route;
        r.evidence = text(reply.get("evidence"));
        r.hint = text(reply.get("hint"));
        return r;
    }
    if truthy(reply.get("covered")) {
        let mut r = with_route(action_result(ActionEffect::SuspectedNoop), route);
        r.evidence = text(reply.get("covered"));
        r.hint = Some(
            "target point was covered by another window; verify with observe or uncover the window"
                .into(),
        );
        return r;
    }
    if reply.get("verified").and_then(Value::as_bool) == Some(true) {
        let mut r = with_route(action_result(ActionEffect::Confirmed), route);
        r.evidence = Some("ax readback matched".into());
        return r;
    }
    if truthy(reply.get("chose")) {
        let route = route.or_else(|| Some("ax".into()));
        let mut r = with_route(action_result(ActionEffect::Confirmed), route);
        r.evidence = Some(format!(
            "chose {}",
            serde_json::to_string(reply.get("chose").unwrap_or(&Value::Null)).unwrap_or_default()
        ));
        return r;
    }
    if let Some(Value::Array(items)) = reply.get("items") {
        let route = route.or_else(|| Some("ax".into()));
        let mut r = with_route(action_result(ActionEffect::Confirmed), route);
        r.evidence = Some(format!("listed {} menu item(s)", items.len()));
        return r;
    }
    if op == "key" {
        let mut r = with_route(action_result(ActionEffect::Unverifiable), route);
        r.hint = Some("keys have no readback; verify with a wait or observe".into());
        return r;
    }
    with_route(action_result(ActionEffect::Unverifiable), route)
}

mod result;
pub use result::{result_for_error, result_for_step, step_note, summarize_effects};
