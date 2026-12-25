//! OpenSkydive `until`/wait condition and timeout parsing (explicit units).
use serde_json::Value;

use crate::adapter::{MappingClass, MappingError};
use crate::ir::Condition;
use crate::openskydive::mapping::{err, non_empty_str};
use crate::validate::{condition_from_json, parse_timeout_ms_value};

/// Parse `timeout_ms` with the shared bounds (`1..=600_000 ms`) from `validate::args`.
pub(crate) fn parse_timeout_ms(
    value: &Value,
    index: Option<usize>,
    field: &str,
) -> Result<u64, MappingError> {
    parse_timeout_ms_value(value)
        .map_err(|reason| err(MappingClass::Units, index, Some(field), reason))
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
