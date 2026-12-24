//! 0-1000 grid conversion and canonical pointer lines.

use serde_json::{json, Value};

use crate::line::types::{Command, ParsedLine};

use super::common::{COORD_VERBS, RECT_VERBS};
use super::draw;
use super::syntax::quote;

pub(crate) const GRID: i64 = 1000;

/// 0-1000 grid -> [0, size - 1] pixels.
pub(crate) fn grid_to_px(value: i64, size: i64) -> i64 {
    let v = value.clamp(0, GRID - 1);
    ((v as f64 / GRID as f64 * size as f64) as i64).clamp(0, size - 1)
}

/// A width or height on the grid -> pixels, at least 1.
pub(crate) fn grid_len_to_px(value: i64, size: i64) -> i64 {
    super::text::round(value.clamp(0, GRID) as f64 / GRID as f64 * size as f64).max(1)
}

/// Canonical line for a pointer command.
pub(crate) fn format_command(cmd: &Command) -> String {
    if draw::is_any_draw_verb(&cmd.verb) {
        return draw::format_line(cmd);
    }
    let a = |k: &str| cmd.args.get(k).and_then(Value::as_i64).unwrap_or(0);
    match cmd.verb.as_str() {
        "move" | "double" => format!("{} {} {}", cmd.verb, a("x"), a("y")),
        "click" => {
            let button = cmd.args.get("button").and_then(Value::as_str).unwrap_or("");
            let count = a("count");
            let tail = format!(" {button}")
                + &if count > 1 {
                    format!(" x{count}")
                } else {
                    String::new()
                };
            format!("click {} {}{tail}", a("x"), a("y"))
        }
        "drag" => format!("drag {} {} {} {}", a("x1"), a("y1"), a("x2"), a("y2")),
        "scroll" => format!("scroll {} {} {} {}", a("x"), a("y"), a("dx"), a("dy")),
        v if RECT_VERBS.contains(&v) => {
            format!("{v} {} {} {} {}", a("x"), a("y"), a("w"), a("h"))
        }
        "point_at" => {
            let label = cmd.args.get("label").and_then(Value::as_str).unwrap_or("");
            format!("point {} {}", a("x"), a("y"))
                + &if label.is_empty() {
                    String::new()
                } else {
                    format!(" {}", quote(label))
                }
        }
        "circle" => format!("circle {} {} {}", a("x"), a("y"), a("r")),
        "arrow" => format!("arrow {} {} {} {}", a("x1"), a("y1"), a("x2"), a("y2")),
        _ => cmd.line.clone(),
    }
}

/// A command written on the 0-1000 grid, in frame pixels.
pub(crate) fn grid_to_frame(cmd: Command, width: i64, height: i64) -> ParsedLine {
    if draw::is_any_draw_verb(&cmd.verb) {
        return draw::to_frame(cmd, width, height);
    }
    if !COORD_VERBS.contains(&cmd.verb.as_str()) {
        return ParsedLine::Command(cmd);
    }
    let mut a = cmd.args.as_object().cloned().unwrap_or_default();
    for (kx, ky) in [("x", "y"), ("x1", "y1"), ("x2", "y2")] {
        if let (Some(x), Some(y)) = (
            a.get(kx).and_then(Value::as_i64),
            a.get(ky).and_then(Value::as_i64),
        ) {
            a.insert(kx.into(), json!(grid_to_px(x, width)));
            a.insert(ky.into(), json!(grid_to_px(y, height)));
        }
    }
    if RECT_VERBS.contains(&cmd.verb.as_str()) {
        let w = a.get("w").and_then(Value::as_i64).unwrap_or(0);
        let h = a.get("h").and_then(Value::as_i64).unwrap_or(0);
        a.insert("w".into(), json!(grid_len_to_px(w, width)));
        a.insert("h".into(), json!(grid_len_to_px(h, height)));
    }
    let mut out = Command {
        verb: cmd.verb,
        args: Value::Object(a),
        line: cmd.line.clone(),
        index: cmd.index,
    };
    out.line = format_command(&out);
    ParsedLine::Command(out)
}
