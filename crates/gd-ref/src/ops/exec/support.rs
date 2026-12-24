use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use crate::ops::common::err;
use crate::protocol::RefError;

pub const SOURCE: &str = "gd-ref-exec-fake-in-memory";
pub(super) const DEFAULT_HASH: &str = "abc123";
pub(super) const AX_TEXT: &str = "Window: \"Calculator\", App: Calculator.\n0 standard window Calculator, ID: main\n\t17 button Description: 5, ID: Five";
// 1x1 transparent PNG, matching OpenSkydive test/native-fake.js.
pub(super) const PNG_BASE64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
pub(super) const FRAME_WINDOW_ID: u64 = 42;
pub(super) const HELPER_PID: u64 = 1234;

/// Persistent in-memory fake helper state for one `gd-ref-fake` process.
#[derive(Debug, Default)]
pub struct ExecState {
    pub(super) apps: BTreeMap<String, AppState>,
}

#[derive(Debug, Clone)]
pub(super) struct AppState {
    pub(super) frame_seq: u32,
    pub(super) hash: String,
    pub(super) capture_seq: u64,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            frame_seq: 0,
            hash: DEFAULT_HASH.into(),
            capture_seq: 0,
        }
    }
}

impl AppState {
    pub(super) fn next_frame(&mut self) -> (u32, String) {
        self.frame_seq = self.frame_seq.saturating_add(1);
        self.hash = format!("{DEFAULT_HASH}-{}", self.frame_seq);
        (self.frame_seq, self.hash.clone())
    }
}

pub(super) fn object<'a>(args: &'a Value, op: &str) -> Result<&'a Map<String, Value>, RefError> {
    args.as_object()
        .ok_or_else(|| err("bad_request", format!("exec.{op} requires object args")))
}

pub(super) fn helper_id(
    obj: &Map<String, Value>,
    req_id: u64,
    gd_op: &str,
) -> Result<u64, RefError> {
    match obj.get("id") {
        None | Some(Value::Null) => Ok(req_id),
        Some(v) => v.as_u64().ok_or_else(|| {
            err(
                "bad_request",
                format!("exec.{gd_op} args.id must be a non-negative integer"),
            )
        }),
    }
}

pub(super) fn helper_op<'a>(
    obj: &'a Map<String, Value>,
    default: Option<&'a str>,
    gd_op: &str,
) -> Result<&'a str, RefError> {
    match obj.get("op") {
        None | Some(Value::Null) => default.ok_or_else(|| {
            err(
                "bad_request",
                format!("exec.{gd_op} requires non-empty string args.op"),
            )
        }),
        Some(Value::String(s)) if !s.is_empty() => Ok(s),
        Some(_) => Err(err(
            "bad_request",
            format!("exec.{gd_op} args.op must be a non-empty string"),
        )),
    }
}

pub(super) fn invalid_args(id: u64, message: impl Into<String>) -> Value {
    json!({
        "id": id,
        "ok": false,
        "code": "invalid_args",
        "error": format!("invalid-args: {}", message.into()),
        "source": SOURCE
    })
}

pub(super) fn unknown_op(id: u64, op: &str) -> Value {
    invalid_args(id, format!("unknown op: {op}"))
}

pub(super) fn require_app(id: u64, obj: &Map<String, Value>) -> Result<&str, Value> {
    obj.get("app")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid_args(id, "app is required"))
}

pub(super) fn is_point(value: &Value) -> bool {
    value
        .as_array()
        .is_some_and(|a| a.len() == 2 && a.iter().all(Value::is_number))
}

pub(super) fn frame_body(seq: u32, hash: &str) -> Value {
    json!({
        "png": PNG_BASE64,
        "width": 1,
        "height": 1,
        "scale": 2,
        "window": FRAME_WINDOW_ID,
        "seq": seq,
        "hash": hash
    })
}
