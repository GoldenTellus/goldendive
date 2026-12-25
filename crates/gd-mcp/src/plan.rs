//! Translate MCP tool arguments into validated `gd-core` Action IR plans.
use std::sync::atomic::{AtomicU64, Ordering};

use gd_core::{ActionPlan, Condition, PlanGroup, Step};
use gd_protocol::Mode;
use serde_json::{Map, Value};

use crate::registry::ToolError;
use crate::runtime::ActRequest;

static PLAN_SEQ: AtomicU64 = AtomicU64::new(1);

const KNOWN_STEP_KEYS: &[&str] = &[
    "click",
    "double",
    "type",
    "key",
    "press",
    "hold",
    "release",
    "scroll",
    "drag",
    "strokes",
    "draw",
    "move",
    "wait",
    "inspect",
    "copy",
    "open",
    "quit",
    "shift",
    "locate_click",
    "fill_password",
    "point_at",
    "say",
    "done",
    "note",
    "task",
    "clear",
    "erase",
    "box",
    "highlight",
    "circle",
    "ellipse",
    "line",
    "arrow",
    "stroke",
    "step",
    "label",
    "card",
    "text",
    "pen",
    "marker",
    "answer",
    "el_press",
    "el_focus",
    "el_type",
];

pub fn parse_mode(value: &str) -> Option<Mode> {
    match value {
        "dry-run" => Some(Mode::DryRun),
        "background" => Some(Mode::Background),
        "drive" => Some(Mode::Drive),
        "guide" => Some(Mode::Guide),
        _ => None,
    }
}

pub fn build_act_request(args: &Value, mode: Mode) -> Result<ActRequest, ToolError> {
    let app = required_text_on_value(args, "app", "arguments.app")?;
    let steps = args
        .get("steps")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("arguments.steps", "expected array"))?;
    if steps.is_empty() {
        return Err(invalid("arguments.steps", "must contain at least one step"));
    }
    let steps = build_steps(steps)?;
    let mut plan = ActionPlan::new(
        format!("mcp-act-{}", PLAN_SEQ.fetch_add(1, Ordering::Relaxed)),
        mode,
        steps,
    );
    plan.app = Some(app.clone());
    plan.timeout_ms = optional_timeout_ms(args.get("timeout_ms"), "arguments.timeout_ms")?;
    plan.until = parse_until(args.get("until"), "arguments.until")?;
    Ok(ActRequest {
        app,
        plan,
        raw: args.clone(),
    })
}

pub fn build_group(args: &Value, mode: Mode) -> Result<(PlanGroup, Value), ToolError> {
    let items = args
        .get("plans")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("arguments.plans", "expected array"))?;
    if !(2..=5).contains(&items.len()) {
        return Err(invalid("arguments.plans", "must contain 2-5 plans"));
    }
    let mut plans = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let path = format!("arguments.plans[{index}]");
        let object = item
            .as_object()
            .ok_or_else(|| invalid(&path, "expected object"))?;
        let cursor = object
            .get("cursor")
            .or_else(|| object.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|cursor| !cursor.is_empty())
            .ok_or_else(|| invalid(&format!("{path}.cursor"), "is required"))?
            .to_string();
        let app = required_text(object, "app", &format!("{path}.app"))?;
        let steps_json = object
            .get("steps")
            .and_then(Value::as_array)
            .ok_or_else(|| invalid(&format!("{path}.steps"), "expected array"))?;
        if steps_json.is_empty() {
            return Err(invalid(
                &format!("{path}.steps"),
                "must contain at least one step",
            ));
        }
        let mut plan = ActionPlan::new(format!("mcp-{cursor}"), mode, build_steps(steps_json)?);
        plan.cursor = Some(cursor);
        plan.app = Some(app);
        plan.timeout_ms =
            optional_timeout_ms(object.get("timeout_ms"), &format!("{path}.timeout_ms"))?;
        plan.until = parse_until(object.get("until"), &format!("{path}.until"))?;
        plans.push(plan);
    }
    let group = PlanGroup::new(plans).map_err(|reason| invalid("arguments.plans", reason))?;
    Ok((group, args.clone()))
}

fn build_steps(items: &[Value]) -> Result<Vec<Step>, ToolError> {
    let mut steps = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let path = format!("arguments.steps[{index}]");
        let object = item
            .as_object()
            .ok_or_else(|| invalid(&path, "expected object"))?;
        if object.is_empty() {
            return Err(invalid(&path, "step must not be empty"));
        }
        let op = canonical_step_op(object, &path)?;
        let mut step = Step::new(format!("s{}", index + 1), op.clone());
        step.args = normalize_step_args(&op, item);
        steps.push(step);
    }
    Ok(steps)
}

/// Normalize MCP shorthand step keys into the canonical arg fields consumed by
/// `gd-core` validation/ SafetyGate (e.g. `{"type": "..."}` -> `text`).
fn normalize_step_args(op: &str, item: &Value) -> Value {
    let mut args = item.clone();
    let Some(object) = args.as_object_mut() else {
        return args;
    };
    match op {
        "text.type" => ensure_alias(object, &["text"], "type", "text"),
        "key.chord" => ensure_alias(object, &["keys", "key"], "press", "key"),
        _ => {}
    }
    args
}

fn ensure_alias(object: &mut Map<String, Value>, existing: &[&str], source: &str, target: &str) {
    if existing.iter().any(|key| object.contains_key(*key)) {
        return;
    }
    if let Some(value) = object.get(source).and_then(Value::as_str) {
        object.insert(target.to_string(), Value::String(value.to_string()));
    }
}

fn canonical_step_op(object: &Map<String, Value>, path: &str) -> Result<String, ToolError> {
    for key in ["op", "verb"] {
        if let Some(value) = object.get(key) {
            let text = value
                .as_str()
                .filter(|text| !text.trim().is_empty())
                .ok_or_else(|| invalid(&format!("{path}.{key}"), "must be a non-empty string"))?;
            return Ok(canonicalize(text));
        }
    }
    for key in KNOWN_STEP_KEYS {
        if object.contains_key(*key) {
            return Ok(canonicalize(key));
        }
    }
    let key = object
        .keys()
        .next()
        .ok_or_else(|| invalid(path, "step must not be empty"))?;
    Ok(format!("step.{key}"))
}

fn canonicalize(verb: &str) -> String {
    match verb {
        "click" | "double" => "pointer.click".into(),
        "move" => "pointer.move".into(),
        "drag" => "pointer.drag".into(),
        "scroll" => "pointer.scroll".into(),
        "type" => "text.type".into(),
        "key" | "press" => "key.chord".into(),
        "hold" => "key.down".into(),
        "release" => "key.up".into(),
        "wait" => "wait.duration".into(),
        "inspect" => "observe.region".into(),
        "copy" => "clipboard.copy".into(),
        "point_at" => "overlay.point".into(),
        "say" => "control.say".into(),
        "done" => "control.done".into(),
        "note" => "memory.note".into(),
        "open" => "app.open".into(),
        "quit" => "app.quit".into(),
        "draw" | "strokes" | "box" | "highlight" | "circle" | "ellipse" | "line" | "arrow"
        | "stroke" | "step" | "label" | "card" | "text" | "pen" | "marker" | "answer" => {
            "overlay.draw".into()
        }
        "clear" | "erase" => "overlay.clear".into(),
        "el_press" => "element.press".into(),
        "el_focus" => "element.focus".into(),
        "el_type" => "element.type".into(),
        "fill_password" => "credential.fill_password".into(),
        "shift" => "element.shift".into(),
        "locate_click" => "locate.click".into(),
        "task" => "task.add".into(),
        other if other.starts_with("el_") => format!("element.{}", &other[3..]),
        other => other.into(),
    }
}

fn parse_until(value: Option<&Value>, path: &str) -> Result<Option<Condition>, ToolError> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Ok(None);
    };
    let object = value
        .as_object()
        .ok_or_else(|| invalid(path, "expected object"))?;
    let present: Vec<&str> = ["ax_contains", "ax_absent", "screen_changed", "vision"]
        .into_iter()
        .filter(|key| object.contains_key(*key))
        .collect();
    if present.len() != 1 {
        return Err(invalid(path, "must contain exactly one condition"));
    }
    let condition = match present[0] {
        "ax_contains" => Condition::AxContains(required_text(object, "ax_contains", path)?),
        "ax_absent" => Condition::AxAbsent(required_text(object, "ax_absent", path)?),
        "screen_changed" => {
            if object.get("screen_changed").and_then(Value::as_bool) != Some(true) {
                return Err(invalid(path, "screen_changed must be true"));
            }
            Condition::ScreenChanged
        }
        "vision" => Condition::Vision(required_text(object, "vision", path)?),
        _ => unreachable!(),
    };
    Ok(Some(condition))
}

fn optional_timeout_ms(value: Option<&Value>, path: &str) -> Result<Option<u64>, ToolError> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Ok(None);
    };
    let number = value
        .as_f64()
        .filter(|n| n.is_finite() && *n >= 0.0)
        .ok_or_else(|| invalid(path, "expected a non-negative number"))?;
    if number > u64::MAX as f64 {
        return Err(invalid(path, "timeout is too large"));
    }
    Ok(Some(number as u64))
}

fn required_text(object: &Map<String, Value>, key: &str, path: &str) -> Result<String, ToolError> {
    let text = object
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .ok_or_else(|| invalid(path, "must be a non-empty string"))?;
    Ok(text.to_string())
}

fn required_text_on_value(args: &Value, key: &str, path: &str) -> Result<String, ToolError> {
    let object = args
        .as_object()
        .ok_or_else(|| invalid("arguments", "expected object"))?;
    required_text(object, key, path)
}

fn invalid(path: &str, reason: &str) -> ToolError {
    ToolError::new("invalid_args", format!("{path}: {reason}"))
}

pub fn required_text_arg(args: &Value, key: &str) -> Result<String, ToolError> {
    required_text_on_value(args, key, &format!("arguments.{key}"))
}
