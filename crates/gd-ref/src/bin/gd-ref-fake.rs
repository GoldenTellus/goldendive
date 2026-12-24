//! Fake gd-ref.v1 reference sidecar (dev-only, protocol adapter; not an upstream oracle).
//!
//! Implemented: hello, ping, echo (debug-only), safety.check (gd-safety diagnostic),
//! lines.parse / lines.feed (gd-core line DSL, diagnostic subset), cancel (ack stub,
//! no job control), shutdown.
//! Documented but not implemented ops return `not_implemented`; unknown ops return `unsupported_op`.
use std::io::{self, BufRead, Write};

use gd_core::{parse_line, Element, ElementTable, LineParser, ParsedLine};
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

fn parsed_json(parsed: ParsedLine) -> Value {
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

fn parse_geometry(args: &Value) -> Result<(Option<u32>, Option<u32>), RefError> {
    let width = match args.get("width") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| err("bad_request", "width must be a positive integer"))?,
        ),
    };
    let height = match args.get("height") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| err("bad_request", "height must be a positive integer"))?,
        ),
    };
    Ok((width, height))
}

fn parse_elements(args: &Value) -> Result<Option<ElementTable>, RefError> {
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
        "lines.parse" => {
            let line = req
                .args
                .get("line")
                .and_then(Value::as_str)
                .ok_or_else(|| err("bad_request", "lines.parse requires string args.line"))?;
            let (width, height) = parse_geometry(&req.args)?;
            let elements = parse_elements(&req.args)?;
            let index = req
                .args
                .get("index")
                .and_then(Value::as_u64)
                .map(|n| n as usize)
                .unwrap_or(0);
            let result = match parse_line(line, width, height, index, elements.as_ref()) {
                Some(p) => parsed_json(p),
                None => json!({"kind": "none"}),
            };
            Ok((result, false))
        }
        "lines.feed" => {
            let chunks = req
                .args
                .get("chunks")
                .and_then(Value::as_array)
                .ok_or_else(|| err("bad_request", "lines.feed requires args.chunks array"))?;
            let mut strings = Vec::with_capacity(chunks.len());
            for c in chunks {
                strings.push(
                    c.as_str()
                        .ok_or_else(|| err("bad_request", "chunks must contain strings"))?,
                );
            }
            let (width, height) = parse_geometry(&req.args)?;
            let elements = parse_elements(&req.args)?;
            let mut parser = LineParser::new(width, height);
            let mut events = Vec::new();
            for chunk in strings {
                for parsed in parser.feed(chunk, elements.as_ref()) {
                    events.push(parsed_json(parsed));
                }
            }
            Ok((
                json!({
                    "events": events,
                    "prose": parser.prose(),
                    "pending": parser.buffer(),
                    "count": events.len(),
                    "source": "gd-core-line-parser-initial"
                }),
                false,
            ))
        }
        "cancel" => {
            let target = req.args.get("target").cloned().unwrap_or(Value::Null);
            Ok((json!({"cancelled": target, "stub": true}), false))
        }
        "shutdown" => Ok((json!({"bye": true}), true)),
        "safety.rules" | "stream.feed" | "action.normalize" | "grounding.parse"
        | "exec.observe" | "exec.act" | "exec.query" | "exec.frame" | "exec.hash"
        | "exec.reset" | "brain.turn" | "provider.stream" => Err(not_implemented(&req.op)),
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
