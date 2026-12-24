use serde_json::json;

use crate::line::types::{ElementTable, ParsedLine};

use super::clean::clean;
use super::commands::parse_numeric_verb;
use super::common::{command, first_upper, reject, Bounds, BASE_VERBS, STRING_VERBS};
use super::draw::{self, is_draw_verb};
use super::elements::parse_element;
use super::input::parse_input_verb;
use super::strings::parse_string_verb;
use super::syntax::{alias, head, label};
use super::text::{is_space, lower, strip};
use super::tokens::{num_prefix, nums, starts_number};

pub fn parse_line(
    line: &str,
    width: Option<u32>,
    height: Option<u32>,
    index: usize,
    elements: Option<&ElementTable>,
) -> Option<ParsedLine> {
    let raw = clean(line);
    if raw.is_empty() || raw.starts_with('#') || raw.starts_with("//") {
        return None;
    }
    let (verb_word, head_rest) = head(&raw)?;
    let verb_raw = lower(verb_word);
    let mut verb = alias(&verb_raw);
    let mut rest = strip(head_rest).to_string();
    if !BASE_VERBS.contains(&verb.as_str()) && !is_draw_verb(&verb) {
        return None;
    }
    let raw = raw.as_str();
    if verb == "ink" {
        let sub = head(&rest);
        let sub_verb = match &sub {
            Some((w, _)) => alias(&lower(w)),
            None => String::new(),
        };
        if !is_draw_verb(&sub_verb) {
            return if first_upper(verb_word) {
                None
            } else {
                reject(
                    raw,
                    "ink needs a shape: box, circle, arrow, line, pen, clear...",
                    index,
                )
            };
        }
        if let Some((_, sub_rest)) = sub {
            verb = sub_verb;
            rest = strip(sub_rest).to_string();
        }
    }
    if verb == "focus"
        || (matches!(verb.as_str(), "press" | "click" | "type" | "point") && rest.starts_with('#'))
    {
        return parse_element(&verb, &verb_raw, verb_word, &rest, raw, index, elements);
    }
    let bounds = Bounds::new(width, height);
    if verb == "point" && starts_number(&rest) {
        return parse_point_coords(&rest, raw, index, bounds);
    }
    if is_draw_verb(&verb) {
        return draw::parse(&verb, verb_word, &rest, raw, index, bounds, elements);
    }
    if STRING_VERBS.contains(&verb.as_str()) {
        return parse_string_verb(&verb, verb_word, &rest, raw, index);
    }
    match verb.as_str() {
        "press" | "hold" | "release" | "task" => parse_input_verb(&verb, &rest, raw, index),
        _ => parse_numeric_verb(&verb, &verb_raw, &rest, raw, index, bounds),
    }
}

fn parse_point_coords(rest: &str, raw: &str, index: usize, bounds: Bounds) -> Option<ParsedLine> {
    let needs = || reject(raw, "point needs X Y: point X Y \"label\"", index);
    let Some((first, after_first)) = num_prefix(rest) else {
        return needs();
    };
    let mut sep = 0;
    for c in after_first.chars() {
        if is_space(c) || c == ',' {
            sep += c.len_utf8();
        } else {
            break;
        }
    }
    if sep == 0 {
        return needs();
    }
    let Some((second, tail)) = num_prefix(&after_first[sep..]) else {
        return needs();
    };
    let Some(xy) = nums(&[first, second], 2) else {
        return needs();
    };
    if !bounds.contains(xy[0], xy[1]) {
        return reject(
            raw,
            format!("point {},{} outside screenshot", xy[0], xy[1]),
            index,
        );
    }
    let Some(l) = label(tail) else {
        return reject(
            raw,
            "point X Y takes an optional quoted label: point X Y \"label\"",
            index,
        );
    };
    Some(command(
        "point_at",
        json!({"x": xy[0], "y": xy[1], "label": l}),
        raw,
        index,
    ))
}
