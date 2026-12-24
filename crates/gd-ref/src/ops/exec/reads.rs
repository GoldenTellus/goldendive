use serde_json::{json, Value};

use super::support::{
    frame_body, helper_id, helper_op, invalid_args, require_app, unknown_op, ExecState, AX_TEXT,
    HELPER_PID, SOURCE,
};
use crate::protocol::RefError;

/// Fake helper `frame`: captures a deterministic 1x1 PNG per app and advances seq/hash.
pub fn frame(state: &mut ExecState, req_id: u64, args: &Value) -> Result<Value, RefError> {
    let obj = super::support::object(args, "frame")?;
    let id = helper_id(obj, req_id, "frame")?;
    let op = helper_op(obj, Some("frame"), "frame")?;
    if op != "frame" {
        return Ok(unknown_op(id, op));
    }
    if obj.get("stream").and_then(Value::as_bool) == Some(true) {
        return Ok(json!({
            "id": id, "ok": false, "code": "unimplemented",
            "error": "unimplemented: fake helper does not stream frames", "source": SOURCE
        }));
    }
    let app = match require_app(id, obj) {
        Ok(app) => app,
        Err(e) => return Ok(e),
    };
    let (seq, hash) = state.apps.entry(app.to_string()).or_default().next_frame();
    let mut out = frame_body(seq, &hash);
    out["id"] = json!(id);
    out["ok"] = json!(true);
    out["op"] = json!("frame");
    out["app"] = json!(app);
    out["source"] = json!(SOURCE);
    Ok(out)
}

/// Fake helper `hash`: deterministic change detector, `"abc123"` before any frame.
pub fn hash(state: &mut ExecState, req_id: u64, args: &Value) -> Result<Value, RefError> {
    let obj = super::support::object(args, "hash")?;
    let id = helper_id(obj, req_id, "hash")?;
    let op = helper_op(obj, Some("hash"), "hash")?;
    if op != "hash" {
        return Ok(unknown_op(id, op));
    }
    let app = match require_app(id, obj) {
        Ok(app) => app,
        Err(e) => return Ok(e),
    };
    let st = state.apps.get(app).cloned().unwrap_or_default();
    Ok(json!({
        "id": id, "ok": true, "source": SOURCE, "op": "hash", "app": app,
        "hash": st.hash, "seq": st.frame_seq
    }))
}

/// Fake helper `reset`: clears one app (when `app` is given) or all apps.
pub fn reset(state: &mut ExecState, req_id: u64, args: &Value) -> Result<Value, RefError> {
    let obj = super::support::object(args, "reset")?;
    let id = helper_id(obj, req_id, "reset")?;
    let op = helper_op(obj, Some("reset"), "reset")?;
    if op != "reset" {
        return Ok(unknown_op(id, op));
    }
    match obj.get("app") {
        None | Some(Value::Null) => {
            let cleared = state.apps.len();
            state.apps.clear();
            Ok(json!({
                "id": id, "ok": true, "source": SOURCE, "op": "reset",
                "scope": "all", "cleared": cleared
            }))
        }
        Some(Value::String(app)) if !app.is_empty() => {
            let cleared = usize::from(state.apps.remove(app).is_some());
            Ok(json!({
                "id": id, "ok": true, "source": SOURCE, "op": "reset",
                "scope": "app", "app": app, "cleared": cleared
            }))
        }
        Some(_) => Ok(invalid_args(
            id,
            "app must be a non-empty string when given",
        )),
    }
}

/// Fake helper `ax` / tool-level `observe`: deterministic AX tree, optional frame capture.
pub fn observe(state: &mut ExecState, req_id: u64, args: &Value) -> Result<Value, RefError> {
    let obj = super::support::object(args, "observe")?;
    let id = helper_id(obj, req_id, "observe")?;
    let op = helper_op(obj, Some("ax"), "observe")?;
    if !matches!(op, "ax" | "observe") {
        return Ok(unknown_op(id, op));
    }
    let screenshot = match obj.get("screenshot") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(v)) => *v,
        Some(_) => return Ok(invalid_args(id, "screenshot must be a boolean")),
    };
    let app = match require_app(id, obj) {
        Ok(app) => app,
        Err(e) => return Ok(e),
    };
    let (capture_id, frame_seq, frame) = {
        let st = state.apps.entry(app.to_string()).or_default();
        st.capture_seq = st.capture_seq.saturating_add(1);
        let capture_id = format!("c{}", st.capture_seq);
        let frame = if screenshot {
            let (seq, hash) = st.next_frame();
            Some(frame_body(seq, &hash))
        } else {
            None
        };
        (capture_id, st.frame_seq, frame)
    };
    let mut out = json!({
        "id": id, "ok": true, "source": SOURCE, "op": "ax", "app": app,
        "text": AX_TEXT, "capture_id": capture_id, "frame_seq": frame_seq
    });
    if let Some(frame) = frame {
        out["frame"] = frame;
    }
    Ok(out)
}

/// Fake helper `query`: `window`, `element`, `pid` and `health`.
pub fn query(_state: &mut ExecState, req_id: u64, args: &Value) -> Result<Value, RefError> {
    let obj = super::support::object(args, "query")?;
    let id = helper_id(obj, req_id, "query")?;
    let op = helper_op(obj, Some("window"), "query")?;
    match op {
        "window" => {
            let app = match require_app(id, obj) {
                Ok(app) => app,
                Err(e) => return Ok(e),
            };
            Ok(json!({
                "id": id, "ok": true, "source": SOURCE, "op": "window", "app": app,
                "x": 10, "y": 20, "width": 300, "height": 400
            }))
        }
        "element" => {
            let app = match require_app(id, obj) {
                Ok(app) => app,
                Err(e) => return Ok(e),
            };
            let has_index = obj.get("index").is_some_and(|v| v.is_u64());
            let want_text = obj
                .get("want")
                .and_then(Value::as_object)
                .and_then(|w| w.get("text"))
                .and_then(Value::as_str);
            if !has_index && want_text.is_none() {
                return Ok(invalid_args(
                    id,
                    "element requires integer index or want {text}",
                ));
            }
            Ok(json!({
                "id": id, "ok": true, "source": SOURCE, "op": "element", "app": app,
                "x": 55, "y": 66, "label": want_text.unwrap_or("5")
            }))
        }
        "pid" => {
            let app = match require_app(id, obj) {
                Ok(app) => app,
                Err(e) => return Ok(e),
            };
            Ok(json!({
                "id": id, "ok": true, "source": SOURCE, "op": "pid",
                "app": app, "pid": HELPER_PID
            }))
        }
        "health" => Ok(json!({
            "id": id, "ok": true, "source": SOURCE, "op": "health",
            "pid": HELPER_PID, "accessibility": true, "screenRecording": true,
            "session": "active", "liveVideo": 0
        })),
        other => Ok(unknown_op(id, other)),
    }
}
