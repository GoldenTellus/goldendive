use serde_json::json;

use crate::line::types::{ElementTable, ParsedLine};

use super::commands::{parse_text_verb, parse_tokens};
use super::common::{
    alias, clean, command, in_bounds, parse_label, reject, split_verb, starts_number,
};
use super::draw::{parse_draw, DRAW_VERBS};
use super::elements::parse_element;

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
    let (word, rest) = split_verb(&raw)?;
    let upper = word.chars().next().is_some_and(char::is_uppercase);
    let mut verb = alias(&word.to_ascii_lowercase());
    let mut rest = rest.trim().to_string();

    if verb == "ink" {
        let (sub, sub_rest) = split_verb(&rest)?;
        let sub = alias(&sub.to_ascii_lowercase());
        if !DRAW_VERBS.contains(&sub.as_str()) {
            return if upper {
                None
            } else {
                Some(reject(&raw, "ink needs a shape", index))
            };
        }
        verb = sub;
        rest = sub_rest.trim().to_string();
    }

    if verb == "focus"
        || (matches!(verb.as_str(), "press" | "click" | "type" | "point") && rest.starts_with('#'))
    {
        return parse_element(&verb, &rest, &raw, index, upper, elements);
    }

    if verb == "point" && starts_number(&rest) {
        return parse_point_coords(&rest, &raw, index, upper, width, height);
    }

    if DRAW_VERBS.contains(&verb.as_str()) {
        return parse_draw(&verb, &rest, &raw, index, upper);
    }

    if matches!(
        verb.as_str(),
        "type" | "say" | "done" | "note" | "point" | "open"
    ) {
        return parse_text_verb(&verb, &rest, &raw, index, upper);
    }

    parse_tokens(&verb, &rest, &raw, index, upper, width, height)
}

fn parse_point_coords(
    rest: &str,
    raw: &str,
    index: usize,
    upper: bool,
    width: Option<u32>,
    height: Option<u32>,
) -> Option<ParsedLine> {
    let rejected = |reason: &str| Some(reject(raw, reason, index));
    let mut parts = rest.splitn(3, |c: char| c.is_whitespace() || c == ',');
    let x: i64 = parts
        .next()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(i64::MIN);
    let y: i64 = parts
        .next()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(i64::MIN);
    if x == i64::MIN || y == i64::MIN || !in_bounds(x, y, width, height) {
        return if upper {
            None
        } else {
            rejected("point needs in-bounds X Y")
        };
    }
    let label = match parts.next() {
        Some(tail) => match parse_label(tail) {
            Some(l) => l,
            None => return rejected("point takes an optional quoted label"),
        },
        None => String::new(),
    };
    Some(command(
        "point_at",
        json!({"x": x, "y": y, "label": label}),
        raw,
        index,
    ))
}
