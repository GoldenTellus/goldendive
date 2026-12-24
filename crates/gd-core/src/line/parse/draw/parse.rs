use serde_json::{json, Map, Value};

use crate::line::types::{Command, ElementTable, ParsedLine};

use super::super::common::{command, first_upper, reject, Bounds};
use super::super::syntax::quoted;
use super::super::text::strip;
use super::super::tokens::{elem_full, number};
use super::geometry::coords;
use super::options::options;
use super::text::draw_text;
use super::tokens::tokens;
use super::{format_line, needs, ELEMENT_SHAPES, LABELED, MAX_STEP, NEEDS_TEXT};

/// One draw line, or None for prose ("Label the field", "Step 1: open it").
#[allow(clippy::too_many_arguments)]
pub(crate) fn parse(
    verb: &str,
    verb_word: &str,
    rest: &str,
    raw: &str,
    index: usize,
    bounds: Bounds,
    elements: Option<&ElementTable>,
) -> Option<ParsedLine> {
    let prose_ok = first_upper(verb_word);
    let bad = |reason: String| {
        if prose_ok {
            None
        } else {
            reject(raw, reason, index)
        }
    };
    if verb == "clear" {
        if !rest.is_empty() {
            return None;
        }
        return Some(command("clear", json!({}), "clear", index));
    }
    let mut toks = match tokens(rest) {
        Ok(t) => t,
        Err(e) => return bad(e.into()),
    };
    if verb == "answer" && toks.first().is_some_and(|t| t.starts_with(':')) {
        toks[0] = toks[0][1..].to_string();
        if toks[0].is_empty() {
            toks.remove(0);
        }
    }
    let first = toks.first().cloned().unwrap_or_default();
    let mut starts = !first.is_empty()
        && (number(&first).is_some()
            || elem_full(&first).is_some()
            || quoted(&first)
            || (verb == "erase" && first.starts_with('@')));
    if verb == "answer" && !toks.is_empty() && !starts && !prose_ok {
        let body = strip(rest.trim_start_matches(':')).replace('"', "\\\"");
        toks = vec![format!("\"{body}\"")];
        starts = true;
    }
    if !starts {
        return None;
    }
    let mut a = Map::new();
    let mut i = 0;
    let mut element = None;
    let mut nums: Vec<i64> = Vec::new();
    if verb == "step" {
        let Some(k) = number(&first) else {
            return bad(needs("step").into());
        };
        if !(1..=MAX_STEP).contains(&k) {
            return bad(format!("step number must be 1-{MAX_STEP}"));
        }
        a.insert("n".into(), json!(k));
        i = 1;
    }
    if let Some(id) = toks.get(i).and_then(|t| elem_full(t)) {
        if !ELEMENT_SHAPES.contains(&verb) {
            return bad(format!("{verb} takes coordinates, not #N"));
        }
        element = Some(id);
        i += 1;
    } else {
        while let Some(v) = toks.get(i).and_then(|t| number(t)) {
            nums.push(v);
            i += 1;
        }
    }
    let mut text_arg = None;
    if i < toks.len() && quoted(&toks[i]) {
        match draw_text(&toks[i], verb) {
            Ok(t) => text_arg = Some(t),
            Err(e) => return bad(e),
        }
        if !LABELED.contains(&verb) && !NEEDS_TEXT.contains(&verb) {
            return bad(format!("{verb} takes no text"));
        }
        i += 1;
    }
    let opts = match options(verb, &toks[i..]) {
        Ok(o) => o,
        Err(e) => return bad(e),
    };
    if NEEDS_TEXT.contains(&verb) && text_arg.is_none() {
        return bad(needs(verb).into());
    }
    let kind;
    if let Some(element) = element {
        let Some(table) = elements else {
            return bad("no element table this turn; use coordinates".into());
        };
        let el = match table.get_element(element as u32) {
            Some(v @ Value::Object(_)) => v.clone(),
            _ => return bad(format!("no element #{element} in the table")),
        };
        a.insert("el".into(), json!(element));
        a.insert("element".into(), el);
        a.insert("table".into(), json!(table.table_id()));
        kind = format!("el_{verb}");
    } else {
        kind = verb.to_string();
        if let Err(reason) = coords(verb, &nums, bounds, &opts, &mut a) {
            return bad(reason);
        }
    }
    if let Some(t) = text_arg {
        let key = if NEEDS_TEXT.contains(&verb) {
            "text"
        } else {
            "label"
        };
        a.insert(key.into(), json!(t));
    }
    a.extend(opts);
    let mut cmd = Command {
        verb: kind,
        args: Value::Object(a),
        line: raw.to_string(),
        index,
    };
    cmd.line = format_line(&cmd);
    Some(ParsedLine::Command(cmd))
}
