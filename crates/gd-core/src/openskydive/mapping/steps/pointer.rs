//! Pointer click/scroll/drag steps (stateful gestures preserved explicitly).
use serde_json::{json, Map, Value};

use crate::adapter::{MappingClass, MappingError};
use crate::ir::{CoordSpace, Step, Target};
use crate::openskydive::mapping::steps::{finite, reject_aux};
use crate::openskydive::mapping::{err, parse_point, parse_target, OpenSkydiveStepContext};
use crate::validate::check_modifiers;

pub(super) fn map_click(
    step_id: &str,
    object: &Map<String, Value>,
    map: &OpenSkydiveStepContext<'_>,
    index: usize,
) -> Result<Step, MappingError> {
    reject_aux(
        object,
        "click",
        &["hold_ms", "count", "modifiers", "option"],
        index,
    )?;
    if let Some(hold) = object.get("hold_ms") {
        let value = finite(hold).ok_or_else(|| {
            err(
                MappingClass::StatefulGesture,
                Some(index),
                Some("hold_ms"),
                "hold_ms must be a number from 0 to 5000",
            )
        })?;
        if !(0.0..=5000.0).contains(&value) {
            return Err(err(
                MappingClass::StatefulGesture,
                Some(index),
                Some("hold_ms"),
                "hold_ms must be 0-5000",
            ));
        }
    }
    if let Some(count) = object.get("count") {
        let value = count.as_u64().ok_or_else(|| {
            err(
                MappingClass::StatefulGesture,
                Some(index),
                Some("count"),
                "count must be 1 or 2",
            )
        })?;
        if !(1..=2).contains(&value) {
            return Err(err(
                MappingClass::StatefulGesture,
                Some(index),
                Some("count"),
                "count must be 1 or 2",
            ));
        }
    }
    if let Some(modifiers) = object.get("modifiers") {
        check_modifiers(modifiers).map_err(|reason| {
            err(
                MappingClass::StatefulGesture,
                Some(index),
                Some("modifiers"),
                reason,
            )
        })?;
    }
    let click = object.get("click").expect("verb value");
    let target = parse_target(click, map, index, "click")?;
    if let Some(option) = object.get("option") {
        let title = option.as_str().map(str::trim).filter(|t| !t.is_empty());
        if title.is_none() {
            return Err(err(
                MappingClass::StatefulGesture,
                Some(index),
                Some("option"),
                "option must be a non-empty menu item title",
            ));
        }
        if !matches!(target, Target::Element { .. }) {
            return Err(err(
                MappingClass::StatefulGesture,
                Some(index),
                Some("option"),
                "option takes the title of a menu item, with an element index of a pop-up or menu button",
            ));
        }
    }
    Ok(Step::new(step_id, "pointer.click")
        .with_target(target)
        .with_args(Value::Object(object.clone())))
}

pub(super) fn map_scroll(
    step_id: &str,
    object: &Map<String, Value>,
    map: &OpenSkydiveStepContext<'_>,
    index: usize,
) -> Result<Step, MappingError> {
    reject_aux(object, "scroll", &[], index)?;
    let value = object.get("scroll").expect("verb value");
    let scroll = value.as_object().ok_or_else(|| {
        err(
            MappingClass::Units,
            Some(index),
            Some("scroll"),
            "scroll needs {target, direction, pages}",
        )
    })?;
    for key in scroll.keys() {
        if !matches!(key.as_str(), "target" | "direction" | "pages" | "unit") {
            return Err(err(
                MappingClass::Validation,
                Some(index),
                Some(key),
                format!("unsupported scroll field '{key}'"),
            ));
        }
    }
    if let Some(unit) = scroll.get("unit") {
        if unit.as_str() != Some("pages") {
            return Err(err(
                MappingClass::Units,
                Some(index),
                Some("scroll.unit"),
                "scroll unit must be 'pages'; pixels are a different unit and are not silently converted",
            ));
        }
    }
    let direction = scroll
        .get("direction")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            err(
                MappingClass::Units,
                Some(index),
                Some("scroll.direction"),
                "scroll needs direction: up, down, left or right",
            )
        })?;
    if !matches!(direction, "up" | "down" | "left" | "right") {
        return Err(err(
            MappingClass::Units,
            Some(index),
            Some("scroll.direction"),
            "scroll direction must be up, down, left or right",
        ));
    }
    let pages = scroll.get("pages").and_then(finite).ok_or_else(|| {
        err(
            MappingClass::Units,
            Some(index),
            Some("scroll.pages"),
            "scroll needs pages (explicit unit, > 0)",
        )
    })?;
    if !(pages > 0.0 && pages <= 1000.0) {
        return Err(err(
            MappingClass::Units,
            Some(index),
            Some("scroll.pages"),
            "scroll pages must be > 0 and <= 1000",
        ));
    }
    let target_value = scroll.get("target").ok_or_else(|| {
        err(
            MappingClass::Validation,
            Some(index),
            Some("scroll.target"),
            "scroll needs a target",
        )
    })?;
    let target = parse_target(target_value, map, index, "scroll.target")?;
    Ok(Step::new(step_id, "pointer.scroll")
        .with_target(target)
        .with_args(json!({
            "scroll": value,
            "target": target_value,
            "direction": direction,
            "pages": pages,
            "unit": "pages",
            "coord_space": "px",
        })))
}

pub(super) fn map_drag(
    step_id: &str,
    object: &Map<String, Value>,
    map: &OpenSkydiveStepContext<'_>,
    index: usize,
) -> Result<Step, MappingError> {
    reject_aux(object, "drag", &["modifiers"], index)?;
    if let Some(modifiers) = object.get("modifiers") {
        check_modifiers(modifiers).map_err(|reason| {
            err(
                MappingClass::StatefulGesture,
                Some(index),
                Some("modifiers"),
                reason,
            )
        })?;
    }
    let value = object.get("drag").expect("verb value");
    let drag = value.as_object().ok_or_else(|| {
        err(
            MappingClass::Validation,
            Some(index),
            Some("drag"),
            "drag needs {from, to}",
        )
    })?;
    for key in drag.keys() {
        if !matches!(key.as_str(), "from" | "to") {
            return Err(err(
                MappingClass::Validation,
                Some(index),
                Some(key),
                format!("unsupported drag field '{key}'"),
            ));
        }
    }
    let from = drag.get("from").ok_or_else(|| {
        err(
            MappingClass::StatefulGesture,
            Some(index),
            Some("drag.from"),
            "drag needs from and to points",
        )
    })?;
    let to = drag.get("to").ok_or_else(|| {
        err(
            MappingClass::StatefulGesture,
            Some(index),
            Some("drag.to"),
            "drag needs from and to points",
        )
    })?;
    let (fx, fy) = parse_point(from, map, index, "drag.from")?;
    let (tx, ty) = parse_point(to, map, index, "drag.to")?;
    let mut args = json!({
        "drag": value,
        "from": [fx, fy],
        "to": [tx, ty],
        "coord_space": "px",
    });
    if let Some(modifiers) = object.get("modifiers") {
        args["modifiers"] = modifiers.clone();
    }
    Ok(Step::new(step_id, "pointer.drag")
        .with_target(Target::Point {
            x: fx,
            y: fy,
            space: CoordSpace::Px,
        })
        .with_args(args))
}
