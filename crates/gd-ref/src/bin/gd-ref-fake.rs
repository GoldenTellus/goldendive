//! Fake gd-ref.v1 reference sidecar (dev-only, protocol adapter; not an upstream oracle).
//!
//! Implemented ops live in `gd_ref::ops`: hello/ping/echo/safety.check/safety.rules/
//! lines.parse/lines.feed/stream.feed/grounding.parse/exec.*/brain.turn/provider.stream/
//! cancel stub/shutdown. `action.normalize` still returns `not_implemented`; unknown ops
//! return `unsupported_op`.
use std::io::{self, BufRead, Write};

use gd_ref::ops;
use gd_ref::ops::err;
use gd_ref::protocol::{parse_request_bytes, response_error, response_ok, Hello, CONTRACT};

const MAX_LINE_BYTES: usize = 1024 * 1024;

fn write_line(out: &mut impl Write, text: &str) -> io::Result<()> {
    writeln!(out, "{text}")?;
    out.flush()
}

fn write_json(out: &mut impl Write, value: &impl serde::Serialize) -> io::Result<()> {
    let text = serde_json::to_string(value).map_err(io::Error::other)?;
    write_line(out, &text)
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
    write_json(&mut out, &hello)?;

    let mut reader = stdin.lock();
    let mut buf = Vec::new();
    let mut state = ops::State::default();
    loop {
        buf.clear();
        let n = reader.read_until(b'\n', &mut buf)?;
        if n == 0 {
            break;
        }
        if buf.len() > MAX_LINE_BYTES {
            let resp = response_error(0, err("line_too_long", "request line exceeds 1 MiB"));
            write_json(&mut out, &resp)?;
            continue;
        }
        let trimmed = buf.trim_ascii();
        if trimmed.is_empty() {
            continue;
        }
        let req = match parse_request_bytes(trimmed) {
            Ok(r) => r,
            Err(e) => {
                write_json(&mut out, &response_error(0, e))?;
                continue;
            }
        };
        let id = req.id;
        match ops::handle_with_state(&mut state, req) {
            Ok((result, stop)) => {
                write_json(&mut out, &response_ok(id, result))?;
                if stop {
                    break;
                }
            }
            Err(e) => write_json(&mut out, &response_error(id, e))?,
        }
    }
    Ok(())
}
