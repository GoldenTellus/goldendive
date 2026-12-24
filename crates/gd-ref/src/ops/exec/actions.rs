use serde_json::{json, Value};

use super::support::{
    helper_id, helper_op, invalid_args, is_point, object, require_app, unknown_op, ExecState,
    SOURCE,
};
use crate::protocol::RefError;

/// Fake helper action ops (`click`, `type`, `key`, `drag`, `scroll`): validated, no input.
pub fn act(_state: &mut ExecState, req_id: u64, args: &Value) -> Result<Value, RefError> {
    let obj = object(args, "act")?;
    let id = helper_id(obj, req_id, "act")?;
    let op = helper_op(obj, None, "act")?;
    let app = match require_app(id, obj) {
        Ok(app) => app,
        Err(e) => return Ok(e),
    };
    let base = |fields: Value| {
        let mut out = json!({
            "id": id, "ok": true, "source": SOURCE, "op": op, "app": app,
            "effect": "unverifiable", "route": "fake"
        });
        if let (Some(dst), Some(src)) = (out.as_object_mut(), fields.as_object()) {
            dst.extend(src.clone());
        }
        out
    };
    match op {
        "click" => {
            let target = obj.get("target");
            if !target.is_some_and(|t| t.is_u64() || is_point(t)) {
                return Ok(invalid_args(id, "click requires target index or [x, y]"));
            }
            Ok(base(json!({"target": target.cloned()})))
        }
        "type" => {
            let Some(text) = obj.get("text").and_then(Value::as_str) else {
                return Ok(invalid_args(id, "type requires string text"));
            };
            Ok(base(json!({"chars": text.chars().count()})))
        }
        "key" => {
            let Some(key) = obj
                .get("key")
                .and_then(Value::as_str)
                .filter(|k| !k.is_empty())
            else {
                return Ok(invalid_args(id, "key requires non-empty string key"));
            };
            let repeat = match obj.get("repeat") {
                None | Some(Value::Null) => 1,
                Some(v) => match v.as_u64() {
                    Some(n) if n > 0 => n,
                    _ => return Ok(invalid_args(id, "repeat must be a positive integer")),
                },
            };
            Ok(base(json!({"key": key, "pressed": repeat})))
        }
        "drag" => {
            let ok = obj.get("from").is_some_and(is_point) && obj.get("to").is_some_and(is_point);
            if !ok {
                return Ok(invalid_args(id, "drag requires from/to [x, y] points"));
            }
            Ok(base(json!({})))
        }
        "scroll" => {
            let target = obj.get("target");
            if !target.is_some_and(|t| t.is_u64() || is_point(t)) {
                return Ok(invalid_args(id, "scroll requires target index or [x, y]"));
            }
            let direction = match obj.get("direction") {
                None | Some(Value::Null) => "down",
                Some(Value::String(s)) if !s.is_empty() => s.as_str(),
                Some(_) => return Ok(invalid_args(id, "direction must be a non-empty string")),
            };
            let pages = match obj.get("pages") {
                None | Some(Value::Null) => 1,
                Some(v) => match v.as_u64() {
                    Some(n) if n > 0 => n,
                    _ => return Ok(invalid_args(id, "pages must be a positive integer")),
                },
            };
            Ok(base(json!({"direction": direction, "pages": pages})))
        }
        other => Ok(unknown_op(id, other)),
    }
}
