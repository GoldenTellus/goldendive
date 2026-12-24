use gd_safety::{evaluate, GateContext, LocalDecider, Platform, Verdict};
use serde_json::{json, Value};

use crate::protocol::{RefError, Request};

pub mod common;
pub mod grounding;
pub mod lines;
pub mod stream;

pub use common::err;

fn safety_check(args: &Value) -> Result<Value, RefError> {
    let command = args
        .get("command")
        .and_then(Value::as_str)
        .ok_or_else(|| err("bad_request", "safety.check requires string args.command"))?;
    let readonly = args
        .get("readonly")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let ctx = GateContext {
        readonly,
        platform: Platform::Macos,
        ..GateContext::default()
    };
    let d = evaluate(command, &ctx, Some(&LocalDecider));
    let verdict = match d.verdict {
        Verdict::Allow => "allow",
        Verdict::Confirm => "confirm",
        Verdict::Deny => "deny",
    };
    Ok(json!({
        "verdict": verdict,
        "reason": d.reason,
        "layer": format!("{:?}", d.layer),
        "source": "gd-safety-initial-diagnostic"
    }))
}

/// Dispatch one fake sidecar request. Returns `(result, stop)`.
pub fn handle(req: Request) -> Result<(Value, bool), RefError> {
    match req.op.as_str() {
        "ping" => Ok((json!({"pong": true}), false)),
        "echo" => Ok((req.args, false)),
        "safety.check" => Ok((safety_check(&req.args)?, false)),
        "lines.parse" => Ok((lines::parse(&req.args)?, false)),
        "lines.feed" => Ok((lines::feed(&req.args)?, false)),
        "stream.feed" => Ok((stream::feed(&req.args)?, false)),
        "grounding.parse" => Ok((grounding::parse(&req.args)?, false)),
        "cancel" => {
            let target = req.args.get("target").cloned().unwrap_or(Value::Null);
            Ok((json!({"cancelled": target, "stub": true}), false))
        }
        "shutdown" => Ok((json!({"bye": true}), true)),
        "safety.rules" | "action.normalize" | "exec.observe" | "exec.act" | "exec.query"
        | "exec.frame" | "exec.hash" | "exec.reset" | "brain.turn" | "provider.stream" => {
            Err(common::not_implemented(&req.op))
        }
        other => Err(err(
            "unsupported_op",
            format!("unsupported fake op: {other}"),
        )),
    }
}
