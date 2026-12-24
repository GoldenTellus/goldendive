use serde_json::{json, Value};

use crate::line::types::ParsedLine;

use super::common::{command, reject};

pub(super) const DRAW_VERBS: [&str; 16] = [
    "box",
    "highlight",
    "circle",
    "ellipse",
    "line",
    "arrow",
    "stroke",
    "step",
    "label",
    "card",
    "text",
    "pen",
    "marker",
    "erase",
    "answer",
    "clear",
];

fn num_json(v: f64) -> Value {
    if v.fract() == 0.0 && v >= i64::MIN as f64 && v <= i64::MAX as f64 {
        json!(v as i64)
    } else {
        json!(v)
    }
}

pub(super) fn parse_draw(
    verb: &str,
    rest: &str,
    raw: &str,
    index: usize,
    upper: bool,
) -> Option<ParsedLine> {
    let rejected = |reason: &str| Some(reject(raw, reason, index));
    if verb == "clear" {
        if !rest.trim().is_empty() {
            return rejected("clear takes no arguments");
        }
        return Some(command("clear", json!({}), raw, index));
    }
    if verb == "erase" {
        return Some(command("erase", json!({"target": rest}), raw, index));
    }
    let tokens: Vec<&str> = rest.split_whitespace().collect();
    let numeric: Vec<f64> = tokens
        .iter()
        .take_while(|t| t.parse::<f64>().is_ok())
        .map(|t| t.parse().unwrap_or(0.0))
        .collect();
    let text = tokens[numeric.len()..].join(" ");
    let n = |i: usize| num_json(numeric[i]);
    let required = match verb {
        "box" | "highlight" | "ellipse" | "card" | "line" | "arrow" => 4,
        "circle" | "step" => 3,
        "label" | "text" => 2,
        "answer" => {
            if rest.trim_start().starts_with('"') {
                0
            } else {
                2
            }
        }
        _ => 0,
    };
    if numeric.len() < required {
        return if upper {
            None
        } else {
            rejected("draw needs coordinates")
        };
    }
    match verb {
        "box" | "highlight" | "ellipse" | "card" => Some(command(
            verb,
            json!({"x": n(0), "y": n(1), "w": n(2), "h": n(3), "text": if verb == "card" { text } else { String::new() }}),
            raw,
            index,
        )),
        "circle" => Some(command(
            "circle",
            json!({"x": n(0), "y": n(1), "r": n(2)}),
            raw,
            index,
        )),
        "line" | "arrow" => Some(command(
            verb,
            json!({"x1": n(0), "y1": n(1), "x2": n(2), "y2": n(3)}),
            raw,
            index,
        )),
        "step" => Some(command(
            "step",
            json!({"step": n(0), "x": n(1), "y": n(2)}),
            raw,
            index,
        )),
        "label" | "text" | "answer" => Some(command(verb, json!({"text": text}), raw, index)),
        "stroke" => {
            if numeric.len() < 4 || numeric.len() % 2 != 0 {
                return rejected("stroke needs at least 2 points");
            }
            Some(command(
                "stroke",
                json!({"points": numeric.iter().map(|v| num_json(*v)).collect::<Vec<_>>()}),
                raw,
                index,
            ))
        }
        "pen" | "marker" => Some(command(
            verb,
            json!({"numbers": numeric.iter().map(|v| num_json(*v)).collect::<Vec<_>>()}),
            raw,
            index,
        )),
        _ => None,
    }
}
