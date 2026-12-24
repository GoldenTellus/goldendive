use serde_json::json;

use crate::line::types::{ElementTable, ParsedLine};

use super::common::{
    command, is_quoted, parse_label, reject, unquote, MAX_ELEMENT_ID, MAX_TYPE_CHARS,
};

pub(super) fn parse_element(
    verb: &str,
    rest: &str,
    raw: &str,
    index: usize,
    _upper: bool,
    elements: Option<&ElementTable>,
) -> Option<ParsedLine> {
    let rejected = |reason: &str| Some(reject(raw, reason, index));
    let body = rest.strip_prefix('#')?;
    let digits_len = body.chars().take_while(char::is_ascii_digit).count();
    let n: u32 = body[..digits_len].parse().ok()?;
    let tail = body[digits_len..].trim();
    if n == 0 || n > MAX_ELEMENT_ID {
        return rejected("element id out of range");
    }
    if verb == "point" {
        let label = parse_label(tail).unwrap_or_default();
        return check_el("el_point", n, Some(&label), None, raw, index, elements);
    }
    if verb == "focus" {
        if !tail.is_empty() {
            return rejected("focus #N takes no options");
        }
        return check_el("el_focus", n, None, None, raw, index, elements);
    }
    if verb == "press" || verb == "click" {
        if !tail.is_empty() {
            return rejected("press #N takes no options");
        }
        return check_el("el_press", n, None, None, raw, index, elements);
    }
    // type #N "text"
    if !is_quoted(tail) {
        return rejected("type #N needs quoted text");
    }
    let text = unquote(tail).unwrap_or_default();
    if text.is_empty() {
        return rejected("type needs text");
    }
    if text.chars().count() > MAX_TYPE_CHARS {
        return rejected("type text too long");
    }
    check_el("el_type", n, None, Some(&text), raw, index, elements)
}

fn check_el(
    verb: &str,
    n: u32,
    label: Option<&str>,
    text: Option<&str>,
    raw: &str,
    index: usize,
    elements: Option<&ElementTable>,
) -> Option<ParsedLine> {
    let rejected = |reason: &str| Some(reject(raw, reason, index));
    let Some(table) = elements else {
        return rejected("no element table this turn; use coordinates");
    };
    let Some(el) = table.get(&n) else {
        return rejected("no element in the table");
    };
    if matches!(verb, "el_press" | "el_type") && !el.enabled {
        return rejected("element is disabled");
    }
    if verb == "el_type" && !el.can_type {
        return rejected("client cannot insert text in this element");
    }
    let mut args = json!({"el": n});
    if let Some(label) = label {
        args["label"] = json!(label);
    }
    if let Some(text) = text {
        args["text"] = json!(text);
    }
    let line = match (verb, text) {
        ("el_type", Some(t)) => format!("type #{} \"{}\"", n, t.replace('"', "\\\"")),
        ("el_point", _) => format!("point #{}", n),
        ("el_focus", _) => format!("focus #{}", n),
        _ => format!("press #{}", n),
    };
    Some(command(verb, args, &line, index))
}
