//! OpenSkydive `act` plan object -> ActionPlan mapping.
use serde_json::{json, Map, Value};

use gd_protocol::Mode;

use crate::adapter::{MappingClass, MappingError};
use crate::coords::FrameDims;
use crate::ir::{ActionPlan, FrameRef};
use crate::openskydive::mapping::condition::{parse_condition, parse_timeout_ms};
use crate::openskydive::mapping::frame::parse_frame;
use crate::openskydive::mapping::steps::step_from_value;
use crate::openskydive::mapping::{err, non_empty_str, MapCtx, OpenSkydiveContext, PLAN_KEYS};

pub fn plan_from_value(
    plan_id: impl Into<String>,
    mode: Mode,
    input: &Value,
    ctx: &OpenSkydiveContext<'_>,
) -> Result<ActionPlan, MappingError> {
    let object = input.as_object().ok_or_else(|| {
        err(
            MappingClass::Validation,
            None,
            None,
            "plan must be an object with app and steps",
        )
    })?;
    for key in object.keys() {
        if !PLAN_KEYS.contains(&key.as_str()) {
            return Err(err(
                MappingClass::Validation,
                None,
                Some(key),
                format!("unsupported OpenSkydive plan field '{key}'"),
            ));
        }
    }
    let app = object
        .get("app")
        .and_then(non_empty_str)
        .ok_or_else(|| {
            err(
                MappingClass::Validation,
                None,
                Some("app"),
                "plan needs a non-empty app",
            )
        })?
        .to_string();
    if object
        .get("static_layout")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Err(err(
            MappingClass::Validation,
            None,
            Some("static_layout"),
            "static_layout prelocate is not executed by the IR engine yet; refusing instead of running un-prelocated vision calls",
        ));
    }
    if let Some(window) = object.get("window").and_then(Value::as_str) {
        if !window.trim().is_empty() {
            return Err(err(
                MappingClass::MissingVerb,
                None,
                Some("window"),
                "window-targeted foreground plans are not supported by the IR executor yet",
            ));
        }
    }
    let mut expected_capture = ctx
        .capture_id
        .clone()
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty());
    if let Some(raw) = object.get("capture_id").filter(|v| !v.is_null()) {
        let capture = non_empty_str(raw).ok_or_else(|| {
            err(
                MappingClass::Snapshot,
                None,
                Some("capture_id"),
                "capture_id must be a non-empty string",
            )
        })?;
        if let Some(existing) = &expected_capture {
            if existing != capture {
                return Err(err(
                    MappingClass::Snapshot,
                    None,
                    Some("capture_id"),
                    format!(
                        "plan capture_id \"{capture}\" conflicts with context capture_id \"{existing}\""
                    ),
                ));
            }
        }
        expected_capture = Some(capture.to_string());
    }
    if let (Some(expected), Some(current)) = (
        &expected_capture,
        ctx.current_capture_id
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty()),
    ) {
        if expected != current {
            return Err(err(
                MappingClass::Snapshot,
                None,
                Some("capture_id"),
                format!(
                    "stale snapshot: capture_id \"{expected}\" does not match current \"{current}\"; observe again"
                ),
            ));
        }
    }
    let (mut frame, max_width) = parse_frame(object, ctx, &expected_capture, None)?;
    if expected_capture.is_none() {
        expected_capture = frame
            .as_ref()
            .and_then(|f| f.capture_id.clone())
            .filter(|c| !c.trim().is_empty());
        if frame.is_none() {
            if let Some(capture) = ctx
                .current_capture_id
                .clone()
                .map(|c| c.trim().to_string())
                .filter(|c| !c.is_empty())
            {
                frame = Some(FrameRef {
                    seq: None,
                    capture_id: Some(capture),
                    display: None,
                    width: None,
                    height: None,
                    scale: None,
                    ts: None,
                });
            }
        }
    }
    if let (Some(frame_cap), Some(current)) = (
        frame
            .as_ref()
            .and_then(|f| f.capture_id.as_deref())
            .map(str::trim)
            .filter(|c| !c.is_empty()),
        ctx.current_capture_id
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty()),
    ) {
        if frame_cap != current {
            return Err(err(
                MappingClass::Snapshot,
                None,
                Some("capture_id"),
                format!(
                    "stale frame snapshot: capture_id \"{frame_cap}\" does not match current \"{current}\"; observe again"
                ),
            ));
        }
    }
    let steps_value = object
        .get("steps")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            err(
                MappingClass::Validation,
                None,
                Some("steps"),
                "plan needs a steps array",
            )
        })?;
    let dims = frame.as_ref().and_then(FrameDims::from_ref);
    let map = MapCtx {
        expected_capture,
        current_capture: ctx
            .current_capture_id
            .clone()
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty()),
        ax_dump: ctx.ax_dump,
        dims,
    };
    let mut steps = Vec::with_capacity(steps_value.len());
    for (index, step_value) in steps_value.iter().enumerate() {
        let step = step_from_value(format!("s{index}"), step_value, &map, index)?;
        steps.push(step);
    }
    let until = match object.get("until").filter(|v| !v.is_null()) {
        Some(value) => Some(parse_condition(value, None, "until")?),
        None => None,
    };
    let timeout_ms = match object.get("timeout_ms").filter(|v| !v.is_null()) {
        Some(value) => Some(parse_timeout_ms(value, None, "timeout_ms")?),
        None => None,
    };
    let mut policy = Map::new();
    policy.insert("upstream".into(), json!("openskydive"));
    policy.insert("source_commit".into(), json!("d4d9796d"));
    for key in ["screenshot", "state"] {
        if let Some(value) = object.get(key) {
            policy.insert(key.into(), value.clone());
        }
    }
    if let Some(width) = max_width {
        policy.insert("max_width".into(), json!(width));
    }
    if let Some(capture) = ctx.capture_id.as_deref() {
        policy.insert("capture_id".into(), json!(capture));
    }
    let mut plan = ActionPlan::new(plan_id, mode, steps);
    plan.app = Some(app);
    plan.frame = frame;
    plan.until = until;
    plan.timeout_ms = timeout_ms;
    plan.policy = Value::Object(policy);
    Ok(plan)
}
