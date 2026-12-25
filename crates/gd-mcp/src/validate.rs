//! Minimal JSON-Schema validation for the 16-tool catalog.
//!
//! Error messages name only the offending field path/type, never argument
//! values (which may contain user text or secrets).
use serde_json::Value;

use crate::registry::ToolError;
use crate::tools::ToolSpec;

/// Validate `args` against a tool's `inputSchema` subset.
pub fn validate_arguments(spec: &ToolSpec, args: &Value) -> Result<(), ToolError> {
    validate_value(&spec.input_schema, args, "arguments")
}

fn invalid(path: &str, expected: &str) -> ToolError {
    ToolError::new("invalid_args", format!("{path}: {expected}"))
}

fn validate_value(schema: &Value, value: &Value, path: &str) -> Result<(), ToolError> {
    if let Some(expected) = schema.get("type").and_then(Value::as_str) {
        let ok = match expected {
            "object" => value.is_object(),
            "array" => value.is_array(),
            "string" => value.is_string(),
            "boolean" => value.is_boolean(),
            "integer" => value.is_i64() || value.is_u64(),
            "number" => value.is_number(),
            "null" => value.is_null(),
            _ => true,
        };
        if !ok {
            return Err(invalid(path, &format!("expected {expected}")));
        }
    }
    if let Some(options) = schema.get("enum").and_then(Value::as_array) {
        if !options.iter().any(|option| option == value) {
            return Err(invalid(path, "value is not one of the allowed options"));
        }
    }
    if let Some(value) = value.as_object() {
        validate_object(schema, value, path)?;
    }
    if let Some(items) = value.as_array() {
        validate_array(schema, items, path)?;
    }
    if let Some(text) = value.as_str() {
        if let Some(min) = schema.get("minLength").and_then(Value::as_u64) {
            if (text.chars().count() as u64) < min {
                return Err(invalid(path, &format!("shorter than {min} characters")));
            }
        }
        if let Some(max) = schema.get("maxLength").and_then(Value::as_u64) {
            if (text.chars().count() as u64) > max {
                return Err(invalid(path, &format!("longer than {max} characters")));
            }
        }
    }
    if let Some(number) = value.as_f64() {
        if let Some(min) = schema.get("minimum").and_then(Value::as_f64) {
            if number < min {
                return Err(invalid(path, "below minimum"));
            }
        }
        if let Some(max) = schema.get("maximum").and_then(Value::as_f64) {
            if number > max {
                return Err(invalid(path, "above maximum"));
            }
        }
    }
    Ok(())
}

fn validate_object(
    schema: &Value,
    object: &serde_json::Map<String, Value>,
    path: &str,
) -> Result<(), ToolError> {
    let properties = schema.get("properties").and_then(Value::as_object);
    if let Some(required) = schema.get("required").and_then(Value::as_array) {
        for key in required.iter().filter_map(Value::as_str) {
            if !object.contains_key(key) {
                return Err(invalid(&format!("{path}.{key}"), "is required"));
            }
        }
    }
    for (key, value) in object {
        let child = format!("{path}.{key}");
        if let Some(prop_schema) = properties.and_then(|map| map.get(key)) {
            validate_value(prop_schema, value, &child)?;
        } else if schema.get("additionalProperties") == Some(&Value::Bool(false)) {
            return Err(invalid(&child, "is not an allowed property"));
        }
    }
    Ok(())
}

fn validate_array(schema: &Value, items: &[Value], path: &str) -> Result<(), ToolError> {
    if let Some(min) = schema.get("minItems").and_then(Value::as_u64) {
        if (items.len() as u64) < min {
            return Err(invalid(path, &format!("needs at least {min} items")));
        }
    }
    if let Some(max) = schema.get("maxItems").and_then(Value::as_u64) {
        if (items.len() as u64) > max {
            return Err(invalid(path, &format!("allows at most {max} items")));
        }
    }
    if let Some(item_schema) = schema.get("items") {
        for (index, item) in items.iter().enumerate() {
            validate_value(item_schema, item, &format!("{path}[{index}]"))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::tools;
    use serde_json::json;

    fn spec(name: &str) -> ToolSpec {
        tools().into_iter().find(|t| t.name == name).unwrap()
    }

    #[test]
    fn validates_required_types_and_unknown_properties() {
        let act = spec("act");
        assert!(validate_arguments(&act, &json!({"app": "Safari", "steps": []})).is_ok());
        let missing = validate_arguments(&act, &json!({"steps": []})).unwrap_err();
        assert_eq!(missing.code, "invalid_args");
        assert!(missing.message.contains("arguments.app"));
        let wrong = validate_arguments(&act, &json!({"app": 3, "steps": []})).unwrap_err();
        assert!(wrong.message.contains("expected string"));
        let extra =
            validate_arguments(&act, &json!({"app": "Safari", "steps": [], "x": 1})).unwrap_err();
        assert!(extra.message.contains("arguments.x"));
        assert!(!extra.message.contains("Safari"));
    }

    #[test]
    fn validates_enums_item_counts_and_nested_objects() {
        let set_mode = spec("set_mode");
        assert!(validate_arguments(&set_mode, &json!({"mode": "drive"})).is_ok());
        assert!(validate_arguments(&set_mode, &json!({"mode": "nope"})).is_err());
        let together = spec("act_together");
        assert!(validate_arguments(&together, &json!({"plans": [{}]})).is_err());
        assert!(validate_arguments(&together, &json!({"plans": [{"a": 1}, {"b": 2}]})).is_ok());
        let six = (0..6).map(|_| json!({})).collect::<Vec<_>>();
        assert!(validate_arguments(&together, &json!({"plans": six})).is_err());
        let search = spec("search_actions");
        assert!(validate_arguments(&search, &json!({"query": 1})).is_err());
    }
}
