use gd_core::{parse_line, LineParser, LineSpace};
use serde_json::{json, Value};

use crate::ops::common::{err, parse_elements, parse_geometry, parsed_json};
use crate::protocol::RefError;

fn parse_space(args: &Value) -> Result<LineSpace, RefError> {
    match args.get("space") {
        None | Some(Value::Null) => Ok(LineSpace::Pixels),
        Some(Value::String(s)) if s == "pixels" => Ok(LineSpace::Pixels),
        Some(Value::String(s)) if s == "norm1000" => Ok(LineSpace::Norm1000),
        Some(Value::String(s)) => Err(err(
            "bad_request",
            format!("unknown coordinate space '{s}'; use pixels or norm1000"),
        )),
        Some(_) => Err(err("bad_request", "space must be a string")),
    }
}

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
    let space = parse_space(args)?;
    let mut parser = LineParser::with_space(width, height, space)
        .map_err(|message| err("bad_request", message))?;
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
        "count": parser.count(),
        "in_fence": parser.in_fence(),
        "source": "gd-core-line-parser"
    }))
}
