use serde_json::{json, Value};

use crate::line::types::ParsedLine;

use super::common::{command, reject, Bounds, MAX_WAIT_MS, MIN_COPY_PX};
use super::text::{lower, py_repr};
use super::tokens::{nums, split_sep, starts_number};

fn click_count(t: &str) -> Option<i64> {
    let mut chars = t.chars();
    if chars.next()? != 'x' {
        return None;
    }
    let d = chars.next()?;
    if chars.next().is_some() || !('1'..='3').contains(&d) {
        return None;
    }
    d.to_digit(10).map(i64::from)
}

pub(super) fn parse_numeric_verb(
    verb: &str,
    verb_raw: &str,
    rest: &str,
    raw: &str,
    index: usize,
    bounds: Bounds,
) -> Option<ParsedLine> {
    let tokens = split_sep(rest);
    let first_is_num = tokens.first().is_some_and(|t| starts_number(t));
    let cmd = |v: &str, args: Value| Some(command(v, args, raw, index));
    match verb {
        "move" | "double" => {
            let Some(xy) = nums(&tokens, 2) else {
                return if first_is_num {
                    reject(raw, format!("{verb} needs X Y"), index)
                } else {
                    None
                };
            };
            if !bounds.contains(xy[0], xy[1]) {
                return reject(
                    raw,
                    format!("point {},{} outside screenshot", xy[0], xy[1]),
                    index,
                );
            }
            cmd(verb, json!({"x": xy[0], "y": xy[1]}))
        }
        "click" => {
            let Some(xy) = nums(&tokens, 2) else {
                return if first_is_num {
                    reject(raw, "click needs X Y", index)
                } else {
                    None
                };
            };
            if !bounds.contains(xy[0], xy[1]) {
                return reject(
                    raw,
                    format!("point {},{} outside screenshot", xy[0], xy[1]),
                    index,
                );
            }
            let mut button = if verb_raw == "rightclick" || verb_raw == "right_click" {
                "right".to_string()
            } else {
                "left".to_string()
            };
            let mut count = 1i64;
            for t in &tokens[2..] {
                let tl = lower(t);
                if matches!(tl.as_str(), "left" | "right" | "middle") {
                    button = tl;
                } else if let Some(c) = click_count(&tl) {
                    count = c;
                } else {
                    return reject(raw, format!("unknown click option {}", py_repr(t)), index);
                }
            }
            if !(1..=3).contains(&count) {
                return reject(raw, "click count must be 1-3", index);
            }
            cmd(
                "click",
                json!({"x": xy[0], "y": xy[1], "button": button, "count": count}),
            )
        }
        "drag" => {
            let Some(v) = nums(&tokens, 4) else {
                return reject(raw, "drag needs X1 Y1 X2 Y2", index);
            };
            if !(bounds.contains(v[0], v[1]) && bounds.contains(v[2], v[3])) {
                return reject(raw, "drag point outside screenshot", index);
            }
            cmd(
                "drag",
                json!({"x1": v[0], "y1": v[1], "x2": v[2], "y2": v[3]}),
            )
        }
        "scroll" => {
            let Some(v) = nums(&tokens, 4) else {
                return reject(raw, "scroll needs X Y DX DY", index);
            };
            if !bounds.contains(v[0], v[1]) {
                return reject(raw, "scroll point outside screenshot", index);
            }
            cmd(
                "scroll",
                json!({"x": v[0], "y": v[1], "dx": v[2], "dy": v[3]}),
            )
        }
        "inspect" => {
            let Some(v) = nums(&tokens, 4) else {
                return reject(raw, "inspect needs X Y W H", index);
            };
            if v[2] <= 0 || v[3] <= 0 {
                return reject(raw, "inspect needs positive W H", index);
            }
            cmd(
                "inspect",
                json!({"x": v[0], "y": v[1], "w": v[2], "h": v[3]}),
            )
        }
        "copy" => {
            let Some(v) = nums(&tokens, 4) else {
                return reject(raw, "copy needs X Y W H", index);
            };
            if v[2] < MIN_COPY_PX || v[3] < MIN_COPY_PX {
                return reject(
                    raw,
                    format!("copy needs W and H of at least {MIN_COPY_PX}"),
                    index,
                );
            }
            if !bounds.contains(v[0], v[1]) {
                return reject(raw, "copy region starts outside screenshot", index);
            }
            cmd("copy", json!({"x": v[0], "y": v[1], "w": v[2], "h": v[3]}))
        }
        "wait" => {
            let Some(v) = nums(&tokens, 1) else {
                return reject(raw, "wait needs MS", index);
            };
            if !(0..=MAX_WAIT_MS).contains(&v[0]) {
                return reject(raw, format!("wait must be 0-{MAX_WAIT_MS} ms"), index);
            }
            cmd("wait", json!({"ms": v[0]}))
        }
        _ => None,
    }
}
