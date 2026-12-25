//! Shared argument parsing and confirmation helpers for vertical plugin executors.
use serde_json::Value;

use crate::manifest::PluginError;

pub(crate) fn invalid(message: impl Into<String>) -> PluginError {
    PluginError::Invalid(format!("invalid_args: {}", message.into()))
}

pub(crate) fn required_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, PluginError> {
    let value = args
        .get(key)
        .ok_or_else(|| invalid(format!("`{key}` is required")))?;
    let text = value
        .as_str()
        .ok_or_else(|| invalid(format!("`{key}` must be a string")))?;
    if text.trim().is_empty() {
        return Err(invalid(format!("`{key}` must not be empty")));
    }
    Ok(text)
}

pub(crate) fn optional_str<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>, PluginError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_str()
            .filter(|text| !text.trim().is_empty())
            .map(Some)
            .ok_or_else(|| invalid(format!("`{key}` must be a non-empty string"))),
    }
}

pub(crate) fn optional_u64(
    args: &Value,
    key: &str,
    default: u64,
    min: u64,
    max: u64,
) -> Result<u64, PluginError> {
    let value = match args.get(key) {
        None | Some(Value::Null) => default,
        Some(value) => value
            .as_u64()
            .ok_or_else(|| invalid(format!("`{key}` must be a non-negative integer")))?,
    };
    if value < min || value > max {
        return Err(invalid(format!("`{key}` must be in {min}..={max}")));
    }
    Ok(value)
}

pub(crate) fn optional_f64(
    args: &Value,
    key: &str,
    default: f64,
    min: f64,
    max: f64,
) -> Result<f64, PluginError> {
    let value = match args.get(key) {
        None | Some(Value::Null) => default,
        Some(value) => value
            .as_f64()
            .filter(|number| number.is_finite())
            .ok_or_else(|| invalid(format!("`{key}` must be a finite number")))?,
    };
    if value < min || value > max {
        return Err(invalid(format!("`{key}` must be in {min}..={max}")));
    }
    Ok(value)
}

pub(crate) fn flag(args: &Value, key: &str, default: bool) -> Result<bool, PluginError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(value) => value
            .as_bool()
            .ok_or_else(|| invalid(format!("`{key}` must be a boolean"))),
    }
}

/// Mutating actions default to dry-run; real writes require both
/// `dry_run: false` and `confirm: true`.
pub(crate) fn mutation_flags(args: &Value) -> Result<(bool, bool), PluginError> {
    let dry_run = flag(args, "dry_run", true)?;
    let confirm = flag(args, "confirm", false)?;
    Ok((dry_run, confirm))
}

pub(crate) fn check_confirmation(dry_run: bool, confirm: bool) -> Result<(), PluginError> {
    if !dry_run && !confirm {
        return Err(PluginError::Invalid(
            "confirmation_required: pass dry_run=false and confirm=true to write files".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_bounded_args_and_confirmation() {
        let args = json!({"name": "x", "n": 5});
        assert_eq!(required_str(&args, "name").unwrap(), "x");
        assert!(required_str(&args, "missing").is_err());
        assert_eq!(optional_u64(&args, "n", 0, 1, 10).unwrap(), 5);
        assert!(optional_u64(&args, "n", 0, 1, 4).is_err());
        assert!(optional_f64(&args, "n", 0.0, 0.0, 2.0).is_err());
        assert_eq!(mutation_flags(&json!({})).unwrap(), (true, false));
        assert!(check_confirmation(false, false).is_err());
        assert_eq!(
            check_confirmation(false, false).unwrap_err().code(),
            "confirmation_required"
        );
        assert!(check_confirmation(true, false).is_ok());
        assert!(check_confirmation(false, true).is_ok());
    }
}
