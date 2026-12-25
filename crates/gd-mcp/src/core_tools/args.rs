//! Input validation helpers for core tool actions.
use serde_json::{Map, Value};

use super::error::invalid;
use crate::registry::ToolError;

pub fn require_object(input: &Value) -> Result<&Map<String, Value>, ToolError> {
    input
        .as_object()
        .ok_or_else(|| invalid("input must be an object"))
}

pub fn check_keys(input: &Map<String, Value>, allowed: &[&str]) -> Result<(), ToolError> {
    if let Some(key) = input.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid(format!("input.{key}: unknown field")));
    }
    Ok(())
}

pub fn action_arg<'a>(
    input: &'a Map<String, Value>,
    allowed: &[&str],
    default: Option<&'a str>,
) -> Result<&'a str, ToolError> {
    match input.get("action") {
        None | Some(Value::Null) => default.ok_or_else(|| invalid("input.action: required")),
        Some(Value::String(action)) => {
            if allowed.contains(&action.as_str()) {
                Ok(action.as_str())
            } else {
                Err(invalid(format!(
                    "input.action: unsupported action '{action}'"
                )))
            }
        }
        Some(_) => Err(invalid("input.action: expected a string")),
    }
}

pub fn required_str<'a>(
    input: &'a Map<String, Value>,
    key: &str,
    max_chars: usize,
) -> Result<&'a str, ToolError> {
    let value = input
        .get(key)
        .ok_or_else(|| invalid(format!("input.{key}: required")))?;
    let text = value
        .as_str()
        .ok_or_else(|| invalid(format!("input.{key}: expected a string")))?;
    if text.trim().is_empty() {
        return Err(invalid(format!("input.{key}: must not be empty")));
    }
    validate_plain(text, max_chars, &format!("input.{key}"))?;
    Ok(text)
}

pub fn optional_str<'a>(
    input: &'a Map<String, Value>,
    key: &str,
    max_chars: usize,
) -> Result<Option<&'a str>, ToolError> {
    match input.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => {
            if text.trim().is_empty() {
                return Err(invalid(format!("input.{key}: must not be empty")));
            }
            validate_plain(text, max_chars, &format!("input.{key}"))?;
            Ok(Some(text))
        }
        Some(_) => Err(invalid(format!("input.{key}: expected a string"))),
    }
}

/// Required multi-line text (newlines/tabs allowed; other controls rejected).
pub fn required_text<'a>(
    input: &'a Map<String, Value>,
    key: &str,
    max_chars: usize,
) -> Result<&'a str, ToolError> {
    let value = input
        .get(key)
        .ok_or_else(|| invalid(format!("input.{key}: required")))?;
    let text = value
        .as_str()
        .ok_or_else(|| invalid(format!("input.{key}: expected a string")))?;
    validate_multiline(text, max_chars, &format!("input.{key}"))?;
    Ok(text)
}

pub fn optional_text<'a>(
    input: &'a Map<String, Value>,
    key: &str,
    max_chars: usize,
) -> Result<Option<&'a str>, ToolError> {
    match input.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => {
            validate_multiline(text, max_chars, &format!("input.{key}"))?;
            Ok(Some(text))
        }
        Some(_) => Err(invalid(format!("input.{key}: expected a string"))),
    }
}

pub fn optional_bool(input: &Map<String, Value>, key: &str) -> Result<Option<bool>, ToolError> {
    match input.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(invalid(format!("input.{key}: expected a boolean"))),
    }
}

pub fn required_number(
    input: &Map<String, Value>,
    key: &str,
    min: f64,
    max: f64,
) -> Result<f64, ToolError> {
    let value = input
        .get(key)
        .ok_or_else(|| invalid(format!("input.{key}: required")))?;
    number_in_range(value, key, min, max)
}

pub fn optional_number(
    input: &Map<String, Value>,
    key: &str,
    min: f64,
    max: f64,
) -> Result<Option<f64>, ToolError> {
    match input.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => Ok(Some(number_in_range(value, key, min, max)?)),
    }
}

pub fn optional_integer(
    input: &Map<String, Value>,
    key: &str,
    min: i64,
    max: i64,
) -> Result<Option<i64>, ToolError> {
    match input.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => Ok(Some(integer_in_range(value, key, min, max)?)),
    }
}

pub fn normalize_hex_color(raw: &str, path: &str) -> Result<String, ToolError> {
    let hex = raw.strip_prefix('#').unwrap_or(raw);
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(invalid(format!("{path}: expected a #rrggbb color")));
    }
    Ok(format!("#{}", hex.to_ascii_lowercase()))
}

fn number_in_range(value: &Value, key: &str, min: f64, max: f64) -> Result<f64, ToolError> {
    let number = value
        .as_f64()
        .filter(|n| n.is_finite())
        .ok_or_else(|| invalid(format!("input.{key}: expected a finite number")))?;
    if number < min || number > max {
        return Err(invalid(format!(
            "input.{key}: expected a number in {min}..={max}"
        )));
    }
    Ok(number)
}

fn integer_in_range(value: &Value, key: &str, min: i64, max: i64) -> Result<i64, ToolError> {
    let number = value
        .as_f64()
        .filter(|n| n.is_finite() && n.fract() == 0.0)
        .ok_or_else(|| invalid(format!("input.{key}: expected an integer")))?;
    if number < min as f64 || number > max as f64 {
        return Err(invalid(format!(
            "input.{key}: expected an integer in {min}..={max}"
        )));
    }
    Ok(number as i64)
}

fn validate_plain(text: &str, max_chars: usize, path: &str) -> Result<(), ToolError> {
    if text.chars().any(|c| c.is_control()) {
        return Err(invalid(format!(
            "{path}: control characters are not allowed"
        )));
    }
    if text.chars().count() > max_chars {
        return Err(invalid(format!("{path}: exceeds {max_chars} characters")));
    }
    Ok(())
}

fn validate_multiline(text: &str, max_chars: usize, path: &str) -> Result<(), ToolError> {
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(invalid(format!("{path}: unsupported control characters")));
    }
    if text.chars().count() > max_chars {
        return Err(invalid(format!("{path}: exceeds {max_chars} characters")));
    }
    Ok(())
}
