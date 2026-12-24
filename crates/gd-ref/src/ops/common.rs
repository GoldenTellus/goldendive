use gd_core::{Element, ElementTable, ParsedLine};
use serde_json::{json, Value};

use crate::protocol::RefError;

pub fn err(code: &str, message: impl Into<String>) -> RefError {
    RefError {
        code: code.into(),
        message: message.into(),
        retryable: false,
        detail: None,
    }
}

pub fn not_implemented(op: &str) -> RefError {
    err(
        "not_implemented",
        format!("op '{op}' is documented but not implemented in gd-ref-fake"),
    )
}

pub fn parsed_json(parsed: ParsedLine) -> Value {
    match parsed {
        ParsedLine::Command(c) => json!({
            "kind": "command",
            "command": {"verb": c.verb, "args": c.args, "line": c.line, "index": c.index}
        }),
        ParsedLine::Rejected(r) => json!({
            "kind": "rejected",
            "rejected": {"raw": r.raw, "reason": r.reason, "index": r.index}
        }),
    }
}

pub fn parse_geometry(args: &Value) -> Result<(Option<u32>, Option<u32>), RefError> {
    let width = parse_positive_dim(args, "width")?;
    let height = parse_positive_dim(args, "height")?;
    Ok((width, height))
}

fn parse_positive_dim(args: &Value, key: &str) -> Result<Option<u32>, RefError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n > 0)
            .map(Some)
            .ok_or_else(|| err("bad_request", format!("{key} must be a positive integer"))),
    }
}

pub fn parse_elements(args: &Value) -> Result<Option<ElementTable>, RefError> {
    let Some(value) = args.get("elements") else {
        return Ok(None);
    };
    if value.is_null() {
        return Ok(None);
    }
    let obj = value.as_object().ok_or_else(|| {
        err(
            "bad_request",
            "elements must be an object keyed by element id",
        )
    })?;
    let mut table = ElementTable::new();
    for (key, val) in obj {
        let id: u32 = key
            .parse()
            .map_err(|_| err("bad_request", format!("invalid element id '{key}'")))?;
        let enabled = val.get("enabled").and_then(Value::as_bool).unwrap_or(true);
        let can_type = val
            .get("can_type")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        table.insert(
            id,
            Element {
                id,
                enabled,
                can_type,
            },
        );
    }
    Ok(Some(table))
}
