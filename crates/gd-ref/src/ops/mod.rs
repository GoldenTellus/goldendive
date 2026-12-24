use gd_safety::{evaluate, GateContext, LocalDecider, Platform, Verdict};
use serde_json::{json, Value};

use crate::protocol::{RefError, Request};

pub mod action;
pub mod brain;
pub mod common;
pub mod exec;
pub mod grounding;
pub mod lines;
pub mod provider;
pub mod safety_rules;
pub mod stream;

pub use common::err;

/// Persistent in-memory sidecar state (currently only `exec.*` helper state).
#[derive(Debug, Default)]
pub struct State {
    pub exec: exec::ExecState,
}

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

/// Dispatch one fake sidecar request with persistent state. Returns `(result, stop)`.
pub fn handle_with_state(state: &mut State, req: Request) -> Result<(Value, bool), RefError> {
    match req.op.as_str() {
        "ping" => Ok((json!({"pong": true}), false)),
        "echo" => Ok((req.args, false)),
        "safety.check" => Ok((safety_check(&req.args)?, false)),
        "safety.rules" => Ok((safety_rules::rules(&req.args)?, false)),
        "lines.parse" => Ok((lines::parse(&req.args)?, false)),
        "lines.feed" => Ok((lines::feed(&req.args)?, false)),
        "stream.feed" => Ok((stream::feed(&req.args)?, false)),
        "grounding.parse" => Ok((grounding::parse(&req.args)?, false)),
        "action.normalize" => Ok((action::normalize(&req.args)?, false)),
        "exec.observe" => Ok((exec::observe(&mut state.exec, req.id, &req.args)?, false)),
        "exec.act" => Ok((exec::act(&mut state.exec, req.id, &req.args)?, false)),
        "exec.query" => Ok((exec::query(&mut state.exec, req.id, &req.args)?, false)),
        "exec.frame" => Ok((exec::frame(&mut state.exec, req.id, &req.args)?, false)),
        "exec.hash" => Ok((exec::hash(&mut state.exec, req.id, &req.args)?, false)),
        "exec.reset" => Ok((exec::reset(&mut state.exec, req.id, &req.args)?, false)),
        "brain.turn" => Ok((brain::turn(&req.args)?, false)),
        "provider.stream" => Ok((provider::stream(&req.args)?, false)),
        "cancel" => {
            let target = req.args.get("target").cloned().unwrap_or(Value::Null);
            Ok((json!({"cancelled": target, "stub": true}), false))
        }
        "shutdown" => Ok((json!({"bye": true}), true)),
        other => Err(err(
            "unsupported_op",
            format!("unsupported fake op: {other}"),
        )),
    }
}

/// Stateless convenience wrapper (fresh state per call; use `handle_with_state` to persist).
pub fn handle(req: Request) -> Result<(Value, bool), RefError> {
    let mut state = State::default();
    handle_with_state(&mut state, req)
}
