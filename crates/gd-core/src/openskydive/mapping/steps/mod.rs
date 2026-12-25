//! OpenSkydive step object -> Action IR Step mapping with explicit non-1:1 classes.
use serde_json::{Map, Value};

use crate::adapter::{MappingClass, MappingError};
use crate::ir::Step;
use crate::openskydive::mapping::condition::parse_timeout_ms;
use crate::openskydive::mapping::err;
use crate::openskydive::mapping::OpenSkydiveStepContext;

mod draw;
mod pointer;
mod shift;
mod text;

use draw::map_draw;
use pointer::{map_click, map_drag, map_scroll};
use shift::map_shift;
use text::{map_fill_password, map_key, map_locate_click, map_quit, map_type, map_wait};

const AUX_KEYS: &[&str] = &[
    "modifiers",
    "hold_ms",
    "count",
    "option",
    "repeat",
    "timeout_ms",
    "to",
];

pub(super) fn reject_aux(
    object: &Map<String, Value>,
    verb: &str,
    allowed: &[&str],
    index: usize,
) -> Result<(), MappingError> {
    for key in object.keys() {
        // `timeout_ms` is a step-level deadline valid with any verb; parsed after verb mapping.
        if key == "timeout_ms" {
            continue;
        }
        if AUX_KEYS.contains(&key.as_str()) && !allowed.contains(&key.as_str()) {
            return Err(err(
                MappingClass::Validation,
                Some(index),
                Some(key),
                format!("step field '{key}' is not valid with '{verb}'"),
            ));
        }
    }
    Ok(())
}

pub(super) fn finite(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.is_finite())
}

pub fn step_from_value(
    step_id: impl Into<String>,
    value: &Value,
    map: &OpenSkydiveStepContext<'_>,
    index: usize,
) -> Result<Step, MappingError> {
    let step_id = step_id.into();
    let object = value.as_object().ok_or_else(|| {
        err(
            MappingClass::Validation,
            Some(index),
            None,
            "step must be an object",
        )
    })?;
    if object.is_empty() {
        return Err(err(
            MappingClass::Validation,
            Some(index),
            None,
            "step must not be empty",
        ));
    }
    if object.contains_key("submit") {
        return Err(err(
            MappingClass::Units,
            Some(index),
            Some("submit"),
            "OpenSkydive steps have no implicit submit; send an explicit {key: \"Return\"} step",
        ));
    }
    if object.contains_key("button") {
        return Err(err(
            MappingClass::MissingVerb,
            Some(index),
            Some("button"),
            "right/middle click buttons are not part of the OpenSkydive act step; use an explicit pointer.button/core op",
        ));
    }
    let mut verbs: Vec<&str> = object
        .keys()
        .map(String::as_str)
        .filter(|key| !AUX_KEYS.contains(key))
        .collect();
    const MISSING_VERBS: &[&str] = &[
        "move",
        "focus",
        "copy",
        "open",
        "inspect",
        "right",
        "middle",
        "double",
        "press",
        "hold",
        "release",
        "say",
        "done",
        "task",
        "fill",
        "jianying",
        "sheet",
        "write",
        "chart",
        "note",
        "icon",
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
        "clear",
        "erase",
        "point_at",
    ];
    if verbs.len() > 1 {
        if let Some(missing) = verbs.iter().find(|v| MISSING_VERBS.contains(v)) {
            return Err(err(
                MappingClass::MissingVerb,
                Some(index),
                Some(missing),
                format!(
                    "OpenSkydive step field '{missing}' has no lossless Action IR mapping with {:?}",
                    verbs
                ),
            ));
        }
    }
    if verbs.len() != 1 {
        return Err(err(
            MappingClass::Validation,
            Some(index),
            None,
            if verbs.is_empty() {
                "step has no verb".to_string()
            } else {
                format!(
                    "step must have exactly one verb, found {}",
                    verbs.join(", ")
                )
            },
        ));
    }
    let verb = verbs.pop().expect("one verb");
    let mut step = match verb {
        "click" => map_click(&step_id, object, map, index),
        "type" => map_type(&step_id, object, index),
        "fill_password" => map_fill_password(&step_id, object, index),
        "key" => map_key(&step_id, object, index),
        "scroll" => map_scroll(&step_id, object, map, index),
        "drag" => map_drag(&step_id, object, map, index),
        "strokes" => map_draw(&step_id, object, index, true),
        "draw" => map_draw(&step_id, object, index, false),
        "shift" => map_shift(&step_id, object, index),
        "locate_click" => map_locate_click(&step_id, object, index),
        "quit" => map_quit(&step_id, object, index),
        "wait" => map_wait(&step_id, object, index),
        other => Err(err(
            MappingClass::MissingVerb,
            Some(index),
            Some(other),
            format!(
                "OpenSkydive step '{other}' has no lossless Action IR mapping; use a supported core verb or a plugin-aware op"
            ),
        )),
    }?;
    if let Some(value) = object.get("timeout_ms").filter(|value| !value.is_null()) {
        step.timeout_ms = Some(parse_timeout_ms(value, Some(index), "timeout_ms")?);
    }
    Ok(step)
}
