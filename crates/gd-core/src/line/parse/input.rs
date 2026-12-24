use serde_json::{json, Value};

use crate::line::types::ParsedLine;

use super::common::{command, reject};
use super::keys::{is_modifier, normalize_key, parse_combo};
use super::syntax::{unquote, unterminated_quote};
use super::text::{lower, py_repr, strip};
use super::tokens::split_sep;

pub(super) fn parse_input_verb(
    verb: &str,
    rest: &str,
    raw: &str,
    index: usize,
) -> Option<ParsedLine> {
    let tokens = split_sep(rest);
    let cmd = |v: &str, args: Value| Some(command(v, args, raw, index));
    match verb {
        "press" => {
            if tokens.is_empty() {
                return reject(raw, "press needs KEY[+KEY]", index);
            }
            let combo = if rest.contains('+') {
                parse_combo(&rest.replace(' ', ""), false)
            } else {
                parse_combo(tokens[0], false)
            };
            match combo {
                Some(keys) => cmd("press", json!({"keys": keys})),
                None => reject(raw, format!("unknown key in {}", py_repr(rest)), index),
            }
        }
        "hold" | "release" => {
            if tokens.is_empty() {
                return reject(raw, format!("{verb} needs KEY"), index);
            }
            if lower(tokens[0]) == "mouse" {
                let button = tokens.get(1).map_or("left".to_string(), |b| lower(b));
                if !matches!(button.as_str(), "left" | "right" | "middle") {
                    let shown = tokens.get(1).copied().unwrap_or("");
                    return reject(
                        raw,
                        format!("unknown mouse button {}", py_repr(shown)),
                        index,
                    );
                }
                return cmd(
                    verb,
                    json!({"key": "mouse", "button": button, "modifier": false}),
                );
            }
            match normalize_key(tokens[0], false) {
                Some(key) => {
                    let modifier = is_modifier(&key);
                    cmd(verb, json!({"key": key, "modifier": modifier}))
                }
                None if verb == "release" && lower(tokens[0]) == "all" => {
                    cmd("release", json!({"key": "all"}))
                }
                None => reject(raw, format!("unknown key {}", py_repr(tokens[0])), index),
            }
        }
        "task" => {
            let (sub_raw, tail) = rest.split_once(' ').unwrap_or((rest, ""));
            let sub = lower(sub_raw);
            if sub == "add" {
                if unterminated_quote(tail) {
                    return reject(raw, "unterminated quoted string", index);
                }
                let text = unquote(tail);
                if text.is_empty() {
                    return reject(raw, "task add needs text", index);
                }
                return cmd("task", json!({"op": "add", "text": text}));
            }
            if sub == "activate" || sub == "done" {
                let tid = strip(tail).trim_matches('"');
                let ok = (1..=18).contains(&tid.len()) && tid.bytes().all(|b| b.is_ascii_digit());
                if !ok {
                    return reject(raw, format!("task {sub} needs a numeric ID"), index);
                }
                let id = tid.parse::<i64>().unwrap_or(0);
                return cmd("task", json!({"op": sub, "id": id}));
            }
            reject(raw, "task needs add|activate|done", index)
        }
        _ => None,
    }
}
