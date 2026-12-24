use serde_json::{json, Map, Value};

use crate::line::types::{Command, ParsedLine, Rejected};

use super::super::grid::{grid_len_to_px, grid_to_px};
use super::super::text::round;
use super::{format_line, is_draw_verb};

fn int(a: &Map<String, Value>, k: &str) -> i64 {
    a.get(k).and_then(Value::as_i64).unwrap_or(0)
}

/// A draw line written on the 0-1000 grid, in frame pixels.
pub(crate) fn to_frame(cmd: Command, width: i64, height: i64) -> ParsedLine {
    if !is_draw_verb(&cmd.verb) {
        return ParsedLine::Command(cmd);
    }
    let orig = cmd.args.as_object().cloned().unwrap_or_default();
    let mut a = orig.clone();
    for (kx, ky) in [("x", "y"), ("x1", "y1"), ("x2", "y2")] {
        if a.contains_key(kx) {
            let (x, y) = (int(&a, kx), int(&a, ky));
            a.insert(kx.into(), json!(grid_to_px(x, width)));
            a.insert(ky.into(), json!(grid_to_px(y, height)));
        }
    }
    let reject = |reason: String| {
        ParsedLine::Rejected(Rejected {
            raw: cmd.line.clone(),
            reason,
            index: cmd.index,
        })
    };
    if (cmd.verb == "line" || cmd.verb == "arrow")
        && (int(&a, "x1"), int(&a, "y1")) == (int(&a, "x2"), int(&a, "y2"))
    {
        return reject(format!("{} needs two different points in pixels", cmd.verb));
    }
    if a.contains_key("w") {
        let x = int(&a, "x");
        let y = int(&a, "y");
        let w = grid_len_to_px(int(&a, "w"), width).min(width - x);
        let h = grid_len_to_px(int(&a, "h"), height).min(height - y);
        a.insert("w".into(), json!(w));
        a.insert("h".into(), json!(h));
    }
    if a.contains_key("r") {
        let mean = round((width + height) as f64 / 2.0);
        let r = grid_len_to_px(int(&a, "r"), mean);
        a.insert("r".into(), json!(r));
    }
    if let Some(pts) = a.get("pts").and_then(Value::as_array).cloned() {
        let px: Vec<[i64; 2]> = pts
            .iter()
            .map(|p| {
                let x = p.get(0).and_then(Value::as_i64).unwrap_or(0);
                let y = p.get(1).and_then(Value::as_i64).unwrap_or(0);
                [grid_to_px(x, width), grid_to_px(y, height)]
            })
            .collect();
        a.insert("pts".into(), json!(px));
    }
    if let Some(moves) = orig.get("moves").and_then(Value::as_array).cloned() {
        let (mut gx, mut gy) = (int(&orig, "x"), int(&orig, "y"));
        let (mut x, mut y) = (int(&a, "x"), int(&a, "y"));
        let mut out = Vec::new();
        for m in &moves {
            gx += m.get(0).and_then(Value::as_i64).unwrap_or(0);
            gy += m.get(1).and_then(Value::as_i64).unwrap_or(0);
            let (nx, ny) = (grid_to_px(gx, width), grid_to_px(gy, height));
            out.push([nx - x, ny - y]);
            x = nx;
            y = ny;
        }
        if !out.iter().any(|m| m[0] != 0 || m[1] != 0) {
            return reject(format!("{} needs a path longer than one pixel", cmd.verb));
        }
        a.insert("moves".into(), json!(out));
    }
    let mut out = Command {
        verb: cmd.verb,
        args: Value::Object(a),
        line: cmd.line,
        index: cmd.index,
    };
    out.line = format_line(&out);
    ParsedLine::Command(out)
}
