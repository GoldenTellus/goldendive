//! OpenSkydive `until`/wait condition and timeout parsing (explicit units).
use serde_json::Value;

use crate::adapter::{MappingClass, MappingError};
use crate::ir::Condition;
use crate::openskydive::mapping::{err, non_empty_str};
use crate::validate::condition_from_json;

pub(crate) fn parse_timeout_ms(
    value: &Value,
    index: Option<usize>,
    field: &str,
) -> Result<u64, MappingError> {
    let number = value
        .as_f64()
        .filter(|n| n.is_finite() && *n >= 0.0 && n.fract() == 0.0 && *n <= u64::MAX as f64)
        .ok_or_else(|| {
            err(
                MappingClass::Units,
                index,
                Some(field),
                "timeout_ms must be a non-negative whole number of milliseconds",
            )
        })?;
    Ok(number as u64)
}

pub(crate) fn parse_condition(
    value: &Value,
    index: Option<usize>,
    field: &str,
) -> Result<Condition, MappingError> {
    let object = value.as_object().ok_or_else(|| {
        err(
            MappingClass::Units,
            index,
            Some(field),
            "condition must be an object {ax_contains|ax_absent|screen_changed|vision}",
        )
    })?;
    let keys: Vec<&str> = object.keys().map(String::as_str).collect();
    if keys.len() != 1 {
        return Err(err(
            MappingClass::Units,
            index,
            Some(field),
            "condition must contain exactly one of ax_contains/ax_absent/screen_changed/vision",
        ));
    }
    let key = keys[0];
    match key {
        "ax_contains" | "ax_absent" | "vision" => {
            if !object[key].is_string() {
                return Err(err(
                    MappingClass::Units,
                    index,
                    Some(field),
                    format!("condition.{key} must be a string"),
                ));
            }
            if key == "vision" && non_empty_str(&object[key]).is_none() {
                return Err(err(
                    MappingClass::Units,
                    index,
                    Some(field),
                    "condition.vision must be a non-empty question",
                ));
            }
        }
        "screen_changed" => {
            if object[key].as_bool() != Some(true) {
                return Err(err(
                    MappingClass::Units,
                    index,
                    Some(field),
                    "condition.screen_changed must be true",
                ));
            }
        }
        other => {
            return Err(err(
                MappingClass::Units,
                index,
                Some(field),
                format!("unknown condition key '{other}'"),
            ))
        }
    }
    condition_from_json(value).ok_or_else(|| {
        err(
            MappingClass::Units,
            index,
            Some(field),
            "malformed condition",
        )
    })
}
