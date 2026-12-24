//! Deterministic fake `brain.turn` diagnostics modeled after OpenSkydive
//! `test/fake-brain.js` (`ScriptBrain`) and gd-model `FakeProvider`.
//!
//! Input `args`:
//! - `messages` (required): array of OpenAI-style message objects; content is not echoed.
//! - `tools` (optional): array of tool names or `{name}` / `{function:{name}}` objects;
//!   names are validated but not echoed.
//! - `deltas`/`text`/`chunk`/`prompt`/`fail`: scripted provider input as documented in
//!   `ops/provider.rs`; without `deltas`/`text`/`prompt` the default reply text is empty
//!   (unlike `provider.stream`, which uses `ops/provider.rs::DEFAULT_SCRIPT`).
//! - `calls` (optional): scripted tool calls in OpenSkydive `tc()` shape
//!   `{id?, type?, function:{name, arguments}}` or shorthand `{id?, name, arguments|args}`;
//!   arguments are normalized to a JSON string and missing ids become `call_1`, `call_2`, ...
//!
//! Result shape: `{text, toolCalls:[{id,type:"function",function:{name,arguments}}],
//! events:[provider events], ms:1, firstTokenMs:1, source}`; on provider failure `text` is
//! empty, `toolCalls` is empty, `events` is `[{type:"error",message}]` and `error` is set.
use serde_json::{json, Value};

use crate::ops::common::err;
use crate::ops::provider;
use crate::protocol::RefError;

pub const SOURCE: &str = "gd-model-fake-provider-brain-diagnostic";

fn check_messages(args: &Value) -> Result<(), RefError> {
    let items = args
        .get("messages")
        .ok_or_else(|| err("bad_request", "brain.turn requires args.messages array"))?
        .as_array()
        .ok_or_else(|| err("bad_request", "messages must be an array of objects"))?;
    if items.iter().any(|m| !m.is_object()) {
        return Err(err("bad_request", "each message must be an object"));
    }
    Ok(())
}

fn check_tools(args: &Value) -> Result<(), RefError> {
    let Some(tools) = args.get("tools").filter(|v| !v.is_null()) else {
        return Ok(());
    };
    let items = tools
        .as_array()
        .ok_or_else(|| err("bad_request", "tools must be an array"))?;
    for item in items {
        let name = if let Some(s) = item.as_str() {
            Some(s)
        } else if let Some(obj) = item.as_object() {
            obj.get("function")
                .and_then(Value::as_object)
                .and_then(|f| f.get("name"))
                .and_then(Value::as_str)
                .or_else(|| obj.get("name").and_then(Value::as_str))
        } else {
            None
        };
        if name.is_none_or(str::is_empty) {
            return Err(err(
                "bad_request",
                "tool must be a non-empty name or an object with name/function.name",
            ));
        }
    }
    Ok(())
}

fn arguments_string(value: Option<&Value>) -> Result<String, RefError> {
    match value {
        None | Some(Value::Null) => Ok("{}".into()),
        Some(Value::String(s)) => Ok(s.clone()),
        Some(other) => serde_json::to_string(other)
            .map_err(|e| err("bad_request", format!("invalid call arguments: {e}"))),
    }
}

fn call_json(index: usize, call: &Value) -> Result<Value, RefError> {
    let obj = call
        .as_object()
        .ok_or_else(|| err("bad_request", "each call must be an object"))?;
    let id = obj
        .get("id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("call_{}", index + 1));
    if let Some(func) = obj.get("function") {
        let f = func
            .as_object()
            .ok_or_else(|| err("bad_request", "call.function must be an object"))?;
        let name = f
            .get("name")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                err(
                    "bad_request",
                    "call.function.name must be a non-empty string",
                )
            })?;
        let arguments = arguments_string(f.get("arguments"))?;
        return Ok(
            json!({"id": id, "type": "function", "function": {"name": name, "arguments": arguments}}),
        );
    }
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| err("bad_request", "call requires function.name or name"))?;
    let arguments = arguments_string(obj.get("arguments").or_else(|| obj.get("args")))?;
    Ok(json!({"id": id, "type": "function", "function": {"name": name, "arguments": arguments}}))
}

fn parse_calls(args: &Value) -> Result<Vec<Value>, RefError> {
    let Some(v) = args.get("calls").filter(|v| !v.is_null()) else {
        return Ok(Vec::new());
    };
    let items = v
        .as_array()
        .ok_or_else(|| err("bad_request", "calls must be an array"))?;
    items
        .iter()
        .enumerate()
        .map(|(i, c)| call_json(i, c))
        .collect()
}

/// `brain.turn`: deterministic scripted brain reply with provider events and tool calls.
pub fn turn(args: &Value) -> Result<Value, RefError> {
    if !args.is_null() && !args.is_object() {
        return Err(err("bad_request", "brain.turn args must be an object"));
    }
    check_messages(args)?;
    check_tools(args)?;
    let tool_calls = parse_calls(args)?;
    let run = provider::run_scripted(args, false)?;
    let failed = run.error.is_some();
    let mut out = json!({
        "text": run.text,
        "toolCalls": if failed { Vec::<Value>::new() } else { tool_calls },
        "events": provider::events_json(&run.events),
        "ms": 1,
        "firstTokenMs": 1,
        "source": SOURCE
    });
    if let Some(message) = run.error {
        out["error"] = json!(message);
    }
    Ok(out)
}
