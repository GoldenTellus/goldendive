use gd_core::{parse_line, LineParser};
use serde_json::{json, Value};

use crate::ops::common::{err, parse_elements, parse_geometry, parsed_json};
use crate::protocol::RefError;

pub fn parse(args: &Value) -> Result<Value, RefError> {
    let line = args
        .get("line")
        .and_then(Value::as_str)
        .ok_or_else(|| err("bad_request", "lines.parse requires string args.line"))?;
    let (width, height) = parse_geometry(args)?;
    let elements = parse_elements(args)?;
    let index = args.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
    Ok(
        match parse_line(line, width, height, index, elements.as_ref()) {
            Some(p) => parsed_json(p),
            None => json!({"kind": "none"}),
        },
    )
}

pub fn feed(args: &Value) -> Result<Value, RefError> {
    let chunks = args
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
    let (width, height) = parse_geometry(args)?;
    let elements = parse_elements(args)?;
    let mut parser = LineParser::new(width, height);
    let mut events = Vec::new();
    for chunk in strings {
        for parsed in parser.feed(chunk, elements.as_ref()) {
            events.push(parsed_json(parsed));
        }
    }
    Ok(json!({
        "events": events,
        "prose": parser.prose(),
        "pending": parser.buffer(),
        "count": events.len(),
        "source": "gd-core-line-parser-initial"
    }))
}
