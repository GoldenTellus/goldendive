//! Type/key/secret/wait/control steps (explicit units and secret safety).
use serde_json::{json, Map, Value};

use crate::adapter::{MappingClass, MappingError};
use crate::ir::{Step, Target};
use crate::openskydive::mapping::condition::{parse_condition, parse_timeout_ms};
use crate::openskydive::mapping::err;
use crate::openskydive::mapping::steps::{finite, reject_aux};
use crate::validate::condition_to_json;

pub(super) fn map_type(
    step_id: &str,
    object: &Map<String, Value>,
    index: usize,
) -> Result<Step, MappingError> {
    reject_aux(object, "type", &["to"], index)?;
    if !object.get("type").is_some_and(Value::is_string) {
        return Err(err(
            MappingClass::Validation,
            Some(index),
            Some("type"),
            "type step needs a string",
        ));
    }
    if let Some(to) = object.get("to") {
        if to.as_str().map(str::trim).is_none_or(str::is_empty) {
            return Err(err(
                MappingClass::Validation,
                Some(index),
                Some("to"),
                "type.to must be a non-empty chat name",
            ));
        }
    }
    let text = object.get("type").and_then(Value::as_str).unwrap_or("");
    let mut args = object.clone();
    args.insert("text".into(), json!(text));
    Ok(Step::new(step_id, "text.type").with_args(Value::Object(args)))
}

pub(super) fn map_fill_password(
    step_id: &str,
    object: &Map<String, Value>,
    index: usize,
) -> Result<Step, MappingError> {
    reject_aux(object, "fill_password", &[], index)?;
    let value = object.get("fill_password").expect("verb value");
    let obj = value.as_object().ok_or_else(|| {
        err(
            MappingClass::Validation,
            Some(index),
            Some("fill_password"),
            "fill_password needs {site, account?}",
        )
    })?;
    for key in obj.keys() {
        if !matches!(key.as_str(), "site" | "account") {
            return Err(err(
                MappingClass::Validation,
                Some(index),
                Some(key),
                "fill_password accepts only {site, account}; never send a plaintext password",
            ));
        }
    }
    let site = obj
        .get("site")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            err(
                MappingClass::Validation,
                Some(index),
                Some("fill_password.site"),
                "fill_password needs a non-empty site",
            )
        })?;
    let account = match obj.get("account") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) if !text.trim().is_empty() => Some(text.trim().to_string()),
        Some(_) => {
            return Err(err(
                MappingClass::Validation,
                Some(index),
                Some("fill_password.account"),
                "fill_password account must be a non-empty string",
            ))
        }
    };
    Ok(Step::new(step_id, "secret.fill")
        .with_target(Target::Secret {
            site: site.to_string(),
            account: account.clone(),
        })
        .with_args(json!({
            "site": site,
            "account": account,
        })))
}

pub(super) fn map_key(
    step_id: &str,
    object: &Map<String, Value>,
    index: usize,
) -> Result<Step, MappingError> {
    reject_aux(object, "key", &["repeat"], index)?;
    let key = object
        .get("key")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .ok_or_else(|| {
            err(
                MappingClass::Validation,
                Some(index),
                Some("key"),
                "key step needs a non-empty key spec",
            )
        })?;
    if let Some(repeat) = object.get("repeat") {
        let value = repeat.as_u64().ok_or_else(|| {
            err(
                MappingClass::StatefulGesture,
                Some(index),
                Some("repeat"),
                "repeat must be a whole number from 1 to 200",
            )
        })?;
        if !(1..=200).contains(&value) {
            return Err(err(
                MappingClass::StatefulGesture,
                Some(index),
                Some("repeat"),
                "repeat must be a whole number from 1 to 200",
            ));
        }
    }
    let mut args = object.clone();
    args.insert("key".into(), json!(key));
    Ok(Step::new(step_id, "key.chord").with_args(Value::Object(args)))
}

pub(super) fn map_locate_click(
    step_id: &str,
    object: &Map<String, Value>,
    index: usize,
) -> Result<Step, MappingError> {
    reject_aux(object, "locate_click", &[], index)?;
    let description = object
        .get("locate_click")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            err(
                MappingClass::Validation,
                Some(index),
                Some("locate_click"),
                "locate_click needs a non-empty description",
            )
        })?;
    Ok(Step::new(step_id, "vision.locate_click").with_args(json!({
        "locate_click": description,
        "description": description,
    })))
}

pub(super) fn map_quit(
    step_id: &str,
    object: &Map<String, Value>,
    index: usize,
) -> Result<Step, MappingError> {
    reject_aux(object, "quit", &[], index)?;
    if object.get("quit").and_then(Value::as_bool) != Some(true) {
        return Err(err(
            MappingClass::Validation,
            Some(index),
            Some("quit"),
            "quit step must be {quit: true}",
        ));
    }
    Ok(Step::new(step_id, "app.quit").with_args(json!({"quit": true})))
}

pub(super) fn map_wait(
    step_id: &str,
    object: &Map<String, Value>,
    index: usize,
) -> Result<Step, MappingError> {
    reject_aux(object, "wait", &["timeout_ms"], index)?;
    let timeout = match object.get("timeout_ms").filter(|v| !v.is_null()) {
        Some(value) => Some(parse_timeout_ms(value, Some(index), "timeout_ms")?),
        None => None,
    };
    let value = object.get("wait").expect("verb value");
    let wait = value.as_object().ok_or_else(|| {
        err(
            MappingClass::Units,
            Some(index),
            Some("wait"),
            "wait needs a condition object or {ms}",
        )
    })?;
    let has_ms = wait.contains_key("ms") || wait.contains_key("duration_ms");
    let condition_keys = wait
        .keys()
        .filter(|k| {
            matches!(
                k.as_str(),
                "ax_contains" | "ax_absent" | "screen_changed" | "vision"
            )
        })
        .count();
    if has_ms {
        if condition_keys > 0 {
            return Err(err(
                MappingClass::Units,
                Some(index),
                Some("wait"),
                "wait must not mix a duration (ms) and a condition",
            ));
        }
        for key in wait.keys() {
            if !matches!(key.as_str(), "ms" | "duration_ms") {
                return Err(err(
                    MappingClass::Validation,
                    Some(index),
                    Some(key),
                    format!("unsupported wait duration field '{key}'"),
                ));
            }
        }
        let ms = wait
            .get("ms")
            .or_else(|| wait.get("duration_ms"))
            .and_then(finite)
            .ok_or_else(|| {
                err(
                    MappingClass::Units,
                    Some(index),
                    Some("wait.ms"),
                    "wait.ms must be a non-negative finite number",
                )
            })?;
        if ms < 0.0 {
            return Err(err(
                MappingClass::Units,
                Some(index),
                Some("wait.ms"),
                "wait.ms must be non-negative",
            ));
        }
        let mut args = json!({"ms": ms, "unit": "ms"});
        if let Some(timeout) = timeout {
            args["timeout_ms"] = json!(timeout);
        }
        return Ok(Step::new(step_id, "wait.duration").with_args(args));
    }
    let condition = parse_condition(value, Some(index), "wait")?;
    let mut args = json!({"condition": condition_to_json(&condition)});
    if let Some(timeout) = timeout {
        args["timeout_ms"] = json!(timeout);
    }
    Ok(Step::new(step_id, "wait.condition").with_args(args))
}
