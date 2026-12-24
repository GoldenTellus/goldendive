use serde_json::{json, Map, Value};

use crate::line::types::{ElementTable, ParsedLine};

use super::common::{
    command, first_upper, reject, MAX_ELEMENT_ID, MAX_LABEL_CHARS, MAX_TYPE_CHARS,
};
use super::syntax::{element_name, label, quote, quoted, unquote};
use super::text::{prefix, strip};
use super::tokens::elem_boundary;

#[allow(clippy::too_many_arguments)]
pub(super) fn parse_element(
    verb: &str,
    verb_raw: &str,
    verb_word: &str,
    rest: &str,
    raw: &str,
    index: usize,
    elements: Option<&ElementTable>,
) -> Option<ParsedLine> {
    let bad = |reason: String| reject(raw, reason, index);
    let Some((n, tail_raw)) = elem_boundary(rest) else {
        return if first_upper(verb_word) {
            None
        } else {
            bad(format!("{verb} needs #N (an element id from the table)"))
        };
    };
    let tail = strip(tail_raw);
    if !(1..=MAX_ELEMENT_ID).contains(&n) {
        return bad(format!("no element #{n} in the table"));
    }
    let mut text_arg = None;
    let mut point_label = None;
    let kind;
    if verb == "point" {
        match label(tail) {
            Some(l) => point_label = Some(l),
            None => {
                return bad("point #N takes an optional quoted label: point #N \"label\"".into())
            }
        }
        kind = "el_point";
    } else if verb == "press" || verb == "click" {
        if verb_raw == "rightclick" || verb_raw == "right_click" || !tail.is_empty() {
            return bad(
                "press #N takes no options; use coordinates for right or multiple clicks".into(),
            );
        }
        kind = "el_press";
    } else if verb == "focus" {
        if !tail.is_empty() {
            return bad("focus #N takes no options".into());
        }
        kind = "el_focus";
    } else {
        let mut t = tail;
        if let Some(rest) = t.strip_prefix(':') {
            t = strip(rest);
        }
        if !quoted(t) {
            return bad("type #N needs quoted text: type #N \"text\"".into());
        }
        let text = unquote(t);
        if text.is_empty() {
            return bad("type needs text".into());
        }
        if text.chars().count() > MAX_TYPE_CHARS {
            return bad(format!("type text longer than {MAX_TYPE_CHARS} chars"));
        }
        text_arg = Some(text);
        kind = "el_type";
    }
    let Some(table) = elements else {
        return bad("no element table this turn; use coordinates".into());
    };
    let el = match table.get_element(n as u32) {
        Some(v @ Value::Object(_)) => v.clone(),
        _ => return bad(format!("no element #{n} in the table")),
    };
    if kind != "el_focus" && kind != "el_point" && el.get("enabled") == Some(&Value::Bool(false)) {
        return bad(format!("element #{n} is disabled"));
    }
    if kind == "el_type" && el.get("can_type") == Some(&Value::Bool(false)) {
        return bad(format!(
            "type #{n} is unavailable: the client cannot insert text in this element"
        ));
    }
    let mut args = Map::new();
    args.insert("el".into(), json!(n));
    args.insert("element".into(), el.clone());
    args.insert("table".into(), json!(table.table_id()));
    let line = if kind == "el_point" {
        let l = point_label.unwrap_or_default();
        let shown = if l.is_empty() {
            prefix(&element_name(&el), MAX_LABEL_CHARS).to_string()
        } else {
            l.clone()
        };
        args.insert("label".into(), json!(shown));
        format!("point #{n}")
            + &if l.is_empty() {
                String::new()
            } else {
                format!(" {}", quote(&l))
            }
    } else if let Some(t) = text_arg {
        args.insert("text".into(), json!(t));
        format!("type #{n} {}", quote(&t))
    } else {
        format!(
            "{} #{n}",
            if kind == "el_focus" { "focus" } else { "press" }
        )
    };
    Some(command(kind, Value::Object(args), &line, index))
}
