use gd_core::ActionResult;
use serde_json::{json, Value};

use crate::ops::common::err;
use crate::protocol::RefError;

/// Normalize helper/step/error payloads through gd-core ActionResult (OpenSkydive semantics).
pub fn normalize(args: &Value) -> Result<Value, RefError> {
    let result = if let Some(error) = args.get("error").filter(|v| !v.is_null()) {
        let refused = args
            .get("refused")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let aborted = args
            .get("aborted")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        gd_core::result_for_error(error, refused, aborted)
    } else if args.get("step").is_some() {
        let step = args
            .get("step")
            .filter(|v| v.is_object())
            .ok_or_else(|| err("bad_request", "action.normalize step must be an object"))?;
        let note = match args.get("note") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => Some(s.as_str()),
            Some(_) => return Err(err("bad_request", "note must be a string")),
        };
        let last = match args.get("lastAction") {
            None | Some(Value::Null) => None,
            Some(v) => Some(
                serde_json::from_value::<ActionResult>(v.clone())
                    .map_err(|e| err("bad_request", format!("invalid lastAction: {e}")))?,
            ),
        };
        gd_core::result_for_step(step, note, last.as_ref())
    } else if let Some(op) = args.get("op").and_then(Value::as_str) {
        let reply = args.get("reply").unwrap_or(args);
        gd_core::from_helper_reply(op, reply)
    } else {
        return Err(err(
            "bad_request",
            "action.normalize needs step (object), error, or op",
        ));
    };
    let mut value = serde_json::to_value(&result).map_err(|e| err("internal", e.to_string()))?;
    value["source"] = json!("gd-core-action-result");
    Ok(value)
}
