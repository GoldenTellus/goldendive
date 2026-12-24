use serde_json::json;

use crate::line::types::ParsedLine;

use super::common::{
    command, in_bounds, is_quoted, reject, unquote, MAX_OPEN_CHARS, MAX_POINT_CHARS,
    MAX_TYPE_CHARS, MAX_WAIT_MS,
};
use super::tokens::{four_nums, parse_click_tail, two_nums};

pub(super) fn parse_text_verb(
    verb: &str,
    rest: &str,
    raw: &str,
    index: usize,
    upper: bool,
) -> Option<ParsedLine> {
    let rejected = |reason: &str| Some(reject(raw, reason, index));
    let text = match unquote(rest) {
        Ok(t) => t,
        Err(()) => return rejected("unterminated quoted string"),
    };
    if upper && !is_quoted(rest) {
        return None;
    }
    if verb == "type" && text.is_empty() {
        return rejected("type needs text");
    }
    if verb == "type" && text.chars().count() > MAX_TYPE_CHARS {
        return rejected("type text too long");
    }
    if verb == "point" && (text.trim().is_empty() || text.chars().count() > MAX_POINT_CHARS) {
        return rejected("point needs a short instruction");
    }
    if verb == "open" && (text.trim().is_empty() || text.chars().count() > MAX_OPEN_CHARS) {
        return rejected("open needs an app, folder or link");
    }
    Some(command(verb, json!({"text": text}), raw, index))
}

pub(super) fn parse_tokens(
    verb: &str,
    rest: &str,
    raw: &str,
    index: usize,
    upper: bool,
    width: Option<u32>,
    height: Option<u32>,
) -> Option<ParsedLine> {
    let rejected = |reason: &str| Some(reject(raw, reason, index));
    let cmd = |v: &str, args: serde_json::Value| Some(command(v, args, raw, index));
    let tokens: Vec<&str> = rest
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .collect();
    match verb {
        "move" | "double" => {
            let Some((x, y)) = two_nums(&tokens) else {
                return if upper { None } else { rejected("needs X Y") };
            };
            if !in_bounds(x, y, width, height) {
                return rejected("coordinates outside screenshot");
            }
            cmd(verb, json!({"x": x, "y": y}))
        }
        "click" => {
            let (button, count) = parse_click_tail(&tokens, 2);
            let Some((x, y)) = two_nums(&tokens) else {
                return if upper { None } else { rejected("needs X Y") };
            };
            if !in_bounds(x, y, width, height) {
                return rejected("coordinates outside screenshot");
            }
            cmd(
                "click",
                json!({"x": x, "y": y, "button": button, "count": count}),
            )
        }
        "drag" => {
            let Some(vals) = four_nums(&tokens) else {
                return if upper {
                    None
                } else {
                    rejected("drag needs X1 Y1 X2 Y2")
                };
            };
            if !in_bounds(vals[0], vals[1], width, height)
                || !in_bounds(vals[2], vals[3], width, height)
            {
                return rejected("drag coordinates outside screenshot");
            }
            cmd(
                "drag",
                json!({"from": [vals[0], vals[1]], "to": [vals[2], vals[3]]}),
            )
        }
        "scroll" => {
            let Some(vals) = four_nums(&tokens) else {
                return if upper {
                    None
                } else {
                    rejected("scroll needs X Y DX DY")
                };
            };
            if !in_bounds(vals[0], vals[1], width, height) {
                return rejected("scroll anchor outside screenshot");
            }
            cmd(
                "scroll",
                json!({"x": vals[0], "y": vals[1], "dx": vals[2], "dy": vals[3]}),
            )
        }
        "wait" => {
            let ms: i64 = tokens.first().and_then(|s| s.parse().ok()).unwrap_or(-1);
            if !(0..=MAX_WAIT_MS as i64).contains(&ms) {
                return rejected("wait needs 0..10000 ms");
            }
            cmd("wait", json!({"ms": ms}))
        }
        "inspect" | "copy" => {
            let Some(vals) = four_nums(&tokens) else {
                return rejected("needs X Y W H");
            };
            if vals[2] <= 0 || vals[3] <= 0 || !in_bounds(vals[0], vals[1], width, height) {
                return rejected("invalid rectangle");
            }
            if verb == "copy" && (vals[2] < 8 || vals[3] < 8) {
                return rejected("copy rectangle too small");
            }
            cmd(
                verb,
                json!({"x": vals[0], "y": vals[1], "w": vals[2], "h": vals[3]}),
            )
        }
        "press" => {
            let raw_keys = tokens.first().copied().unwrap_or("");
            if raw_keys.is_empty() {
                return rejected("press needs KEY[+KEY]");
            }
            let keys: Vec<&str> = raw_keys.split('+').filter(|k| !k.is_empty()).collect();
            if keys.is_empty() {
                return rejected("press needs KEY[+KEY]");
            }
            cmd("press", json!({"keys": keys, "combo": raw_keys}))
        }
        "hold" | "release" => {
            let target = tokens.join(" ");
            if target.is_empty() {
                return rejected("hold/release needs a key or mouse button");
            }
            cmd(verb, json!({"target": target}))
        }
        "task" => {
            let sub = tokens.first().copied().unwrap_or("");
            match sub {
                "add" | "activate" | "done" => cmd(
                    "task",
                    json!({"action": sub, "text": tokens[1..].join(" ")}),
                ),
                _ => rejected("task needs add|activate|done"),
            }
        }
        "open" => cmd("open", json!({"text": rest})),
        _ => None,
    }
}
