//! Fake gd-ref.v1 reference sidecar (dev-only, protocol adapter; not an upstream oracle).
//!
//! Implemented: hello, ping, echo (debug-only), safety.check (gd-safety diagnostic),
//! cancel (ack stub, no job control), shutdown.
//! Documented but not implemented ops return `not_implemented`; unknown ops return `unsupported_op`.
use std::io::{self, BufRead, Write};

use gd_ref::protocol::{
    parse_request_bytes, response_error, response_ok, Hello, RefError, Request, CONTRACT,
};
use gd_safety::{evaluate, GateContext, LocalDecider, Platform, Verdict};
use serde_json::{json, Value};

const MAX_LINE_BYTES: usize = 1024 * 1024;

fn err(code: &str, message: impl Into<String>) -> RefError {
    RefError {
        code: code.into(),
        message: message.into(),
        retryable: false,
        detail: None,
    }
}

fn not_implemented(op: &str) -> RefError {
    err(
        "not_implemented",
        format!("op '{op}' is documented but not implemented in gd-ref-fake"),
    )
}

fn handle(req: Request) -> Result<(Value, bool), RefError> {
    match req.op.as_str() {
        "ping" => Ok((json!({"pong": true}), false)),
        "echo" => Ok((req.args, false)),
        "safety.check" => {
            let command = req
                .args
                .get("command")
                .and_then(Value::as_str)
                .ok_or_else(|| err("bad_request", "safety.check requires string args.command"))?;
            let readonly = req
                .args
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
            Ok((
                json!({
                    "verdict": verdict,
                    "reason": d.reason,
                    "layer": format!("{:?}", d.layer),
                    "source": "gd-safety-initial-diagnostic"
                }),
                false,
            ))
        }
        "cancel" => {
            let target = req.args.get("target").cloned().unwrap_or(Value::Null);
            Ok((json!({"cancelled": target, "stub": true}), false))
        }
        "shutdown" => Ok((json!({"bye": true}), true)),
        "safety.rules" | "lines.parse" | "lines.feed" | "stream.feed" | "action.normalize"
        | "grounding.parse" | "exec.observe" | "exec.act" | "exec.query" | "exec.frame"
        | "exec.hash" | "exec.reset" | "brain.turn" | "provider.stream" => {
            Err(not_implemented(&req.op))
        }
        other => Err(err(
            "unsupported_op",
            format!("unsupported fake op: {other}"),
        )),
    }
}

fn write_line(out: &mut impl Write, text: &str) -> io::Result<()> {
    writeln!(out, "{text}")?;
    out.flush()
}

fn main() -> io::Result<()> {
    let stdin = io::stdin();
    let mut out = io::stdout().lock();
    let hello = Hello {
        v: CONTRACT.into(),
        event: "hello".into(),
        language: "rust".into(),
        implementation: "goldendive-fake-ref".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        schema_digest: gd_protocol::schema_sha256(),
    };
    let hello_json = serde_json::to_string(&hello).map_err(io::Error::other)?;
    write_line(&mut out, &hello_json)?;

    let mut reader = stdin.lock();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let n = reader.read_until(b'\n', &mut buf)?;
        if n == 0 {
            break;
        }
        if buf.len() > MAX_LINE_BYTES {
            let resp = response_error(0, err("line_too_long", "request line exceeds 1 MiB"));
            write_line(
                &mut out,
                &serde_json::to_string(&resp).map_err(io::Error::other)?,
            )?;
            continue;
        }
        let trimmed = buf.trim_ascii();
        if trimmed.is_empty() {
            continue;
        }
        let req = match parse_request_bytes(trimmed) {
            Ok(r) => r,
            Err(e) => {
                let resp = response_error(0, e);
                write_line(
                    &mut out,
                    &serde_json::to_string(&resp).map_err(io::Error::other)?,
                )?;
                continue;
            }
        };
        let id = req.id;
        match handle(req) {
            Ok((result, stop)) => {
                let resp = response_ok(id, result);
                write_line(
                    &mut out,
                    &serde_json::to_string(&resp).map_err(io::Error::other)?,
                )?;
                if stop {
                    break;
                }
            }
            Err(e) => {
                let resp = response_error(id, e);
                write_line(
                    &mut out,
                    &serde_json::to_string(&resp).map_err(io::Error::other)?,
                )?;
            }
        }
    }
    Ok(())
}
