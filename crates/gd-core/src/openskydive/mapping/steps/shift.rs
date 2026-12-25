//! Shift step with explicit units/scale preservation.
use serde_json::{json, Map, Value};

use crate::adapter::{MappingClass, MappingError};
use crate::ir::Step;
use crate::openskydive::mapping::err;
use crate::openskydive::mapping::steps::{finite, reject_aux};
use crate::validate::check_modifiers;

pub(super) fn map_shift(
    step_id: &str,
    object: &Map<String, Value>,
    index: usize,
) -> Result<Step, MappingError> {
    reject_aux(object, "shift", &["modifiers"], index)?;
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
    let value = object.get("shift").expect("verb value");
    let shift = value.as_object().ok_or_else(|| {
        err(
            MappingClass::Units,
            Some(index),
            Some("shift"),
            "shift needs {target, by, px_per_unit | pt_per_unit}",
        )
    })?;
    for key in shift.keys() {
        if !matches!(
            key.as_str(),
            "target"
                | "by"
                | "axis"
                | "readout"
                | "toggle"
                | "fps"
                | "tolerance"
                | "px_per_unit"
                | "pt_per_unit"
                | "unit"
        ) {
            return Err(err(
                MappingClass::Validation,
                Some(index),
                Some(key),
                format!("unsupported shift field '{key}'"),
            ));
        }
    }
    if shift
        .get("target")
        .and_then(Value::as_str)
        .map(str::trim)
        .is_none_or(str::is_empty)
    {
        return Err(err(
            MappingClass::Units,
            Some(index),
            Some("shift.target"),
            "shift.target must be the non-empty AX text of the element to move",
        ));
    }
    let by = shift.get("by").and_then(finite).ok_or_else(|| {
        err(
            MappingClass::Units,
            Some(index),
            Some("shift.by"),
            "shift.by must be a finite non-zero number of units",
        )
    })?;
    if by == 0.0 {
        return Err(err(
            MappingClass::Units,
            Some(index),
            Some("shift.by"),
            "shift.by must be non-zero",
        ));
    }
    if let Some(axis) = shift.get("axis") {
        if !matches!(axis.as_str(), Some("x") | Some("y")) {
            return Err(err(
                MappingClass::Units,
                Some(index),
                Some("shift.axis"),
                "shift.axis must be x or y",
            ));
        }
    }
    let px = shift.get("px_per_unit").and_then(finite);
    let pt = shift.get("pt_per_unit").and_then(finite);
    for (name, value) in [("px_per_unit", px), ("pt_per_unit", pt)] {
        if shift.contains_key(name) && value.is_none_or(|v| v <= 0.0) {
            return Err(err(
                MappingClass::Units,
                Some(index),
                Some("shift"),
                format!("shift.{name} must be a positive finite number"),
            ));
        }
    }
    if px.is_none() && pt.is_none() {
        return Err(err(
            MappingClass::Units,
            Some(index),
            Some("shift"),
            "shift needs px_per_unit (screenshot pixels per unit) or pt_per_unit",
        ));
    }
    if let Some(tolerance) = shift.get("tolerance").and_then(finite) {
        if tolerance < 0.0 {
            return Err(err(
                MappingClass::Units,
                Some(index),
                Some("shift.tolerance"),
                "shift.tolerance must be non-negative",
            ));
        }
    }
    if let Some(fps) = shift.get("fps").and_then(finite) {
        if fps <= 0.0 {
            return Err(err(
                MappingClass::Units,
                Some(index),
                Some("shift.fps"),
                "shift.fps must be positive",
            ));
        }
    }
    let unit = shift
        .get("unit")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .unwrap_or("s");
    let mut args = shift.clone();
    args.insert(
        "axis".into(),
        json!(shift.get("axis").and_then(Value::as_str).unwrap_or("x")),
    );
    args.insert("unit".into(), json!(unit));
    args.insert(
        "tolerance".into(),
        json!(shift.get("tolerance").and_then(finite).unwrap_or(0.1)),
    );
    let mut step = Step::new(step_id, "element.shift").with_args(Value::Object(args));
    if let Some(modifiers) = object.get("modifiers") {
        let mut args = step.args.clone();
        args["modifiers"] = modifiers.clone();
        step.args = args;
    }
    Ok(step)
}
