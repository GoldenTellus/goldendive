use super::super::syntax::unquote;
use super::super::text::{is_printable, is_printable_char, split_ws, strip};
use super::mdlinks::strip_links;
use super::secret::asks_for_secret;
use super::{MAX_ANSWER, MAX_CARD, MAX_LABEL, MAX_TEXT, NEEDS_TEXT};

pub(crate) fn draw_text(raw: &str, verb: &str) -> Result<String, String> {
    let mut text = unquote(raw);
    if verb == "card" || verb == "answer" {
        let limit = if verb == "card" { MAX_CARD } else { MAX_ANSWER };
        text = strip(&text).to_string();
        if text.is_empty() {
            return Err(format!("{verb} needs text"));
        }
        if text.chars().count() > limit {
            return Err(format!("{verb} text longer than {limit} chars"));
        }
        if text
            .chars()
            .any(|c| !(is_printable_char(c) || c == '\n' || c == '\t'))
        {
            return Err(format!("{verb} text has control characters"));
        }
        text = strip_links(&text);
    } else {
        text = split_ws(&text).join(" ");
        let limit = if verb == "text" { MAX_TEXT } else { MAX_LABEL };
        if NEEDS_TEXT.contains(&verb) && text.is_empty() {
            return Err(format!("{verb} needs text"));
        }
        if text.chars().count() > limit || !is_printable(&text) {
            return Err(format!(
                "{verb} text must be 1-{limit} printable chars on one line"
            ));
        }
    }
    if asks_for_secret(&text) {
        return Err(format!(
            "{verb} text asks for a password or code: StarDive never asks for one on screen"
        ));
    }
    Ok(text)
}
