use serde_json::json;

use crate::line::types::ParsedLine;

use super::common::{
    command, first_upper, reject, MAX_OPEN_CHARS, MAX_POINT_CHARS, MAX_TYPE_CHARS,
};
use super::links::link_error;
use super::syntax::{quoted, unquote, unterminated_quote};
use super::text::{is_printable, strip};

pub(super) fn parse_string_verb(
    verb: &str,
    verb_word: &str,
    rest: &str,
    raw: &str,
    index: usize,
) -> Option<ParsedLine> {
    let mut rest = rest.to_string();
    if !quoted(&rest) && first_upper(verb_word) {
        return None;
    }
    if let Some(t) = rest.strip_prefix(':') {
        rest = strip(t).to_string();
    }
    if unterminated_quote(&rest) {
        return reject(raw, "unterminated quoted string", index);
    }
    let text = unquote(&rest);
    if verb == "type" && text.is_empty() {
        return reject(raw, "type needs text", index);
    }
    if verb == "type" && text.chars().count() > MAX_TYPE_CHARS {
        return reject(
            raw,
            format!("type text longer than {MAX_TYPE_CHARS} chars"),
            index,
        );
    }
    if verb == "point"
        && (strip(&text).is_empty()
            || text.chars().count() > MAX_POINT_CHARS
            || !is_printable(&text))
    {
        return reject(
            raw,
            format!("point needs one short instruction (1-{MAX_POINT_CHARS} printable chars)"),
            index,
        );
    }
    if verb == "open" {
        if strip(&text).is_empty() || text.chars().count() > MAX_OPEN_CHARS || !is_printable(&text)
        {
            return reject(
                raw,
                format!("open needs an app, folder or link (1-{MAX_OPEN_CHARS} printable chars)"),
                index,
            );
        }
        if let Some(error) = link_error(&text) {
            return reject(raw, error, index);
        }
    }
    Some(command(verb, json!({"text": text}), raw, index))
}
