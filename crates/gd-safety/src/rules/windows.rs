//! Windows shell deny orchestration (`windows_deny`, readings, `windows_asks`).

use super::windows_ask;
use super::windows_cmd::dangerous_command;
use super::windows_norm::{caret_quote_reading, marks_removed, windows_deny_texts};
use super::windows_prose::prose_start;
use super::windows_ps::{defender_off, eq_iex, ps_encoded_deny};

fn deny_reading(text: &str, allow_start: bool) -> bool {
    let low = text.to_ascii_lowercase();
    defender_off(&low)
        || eq_iex(&low)
        || ps_encoded_deny(&low)
        || dangerous_command(text, allow_start)
}

pub fn windows_deny(text: &str) -> bool {
    let prose = prose_start(text);
    let mut raw = vec![text.to_string()];
    let removed = marks_removed(text);
    if removed != text {
        raw.push(removed.clone());
    }
    if text.chars().any(|c| matches!(c, '^' | '`' | '\'' | '"')) {
        let caret = caret_quote_reading(text);
        if !raw.contains(&caret) {
            raw.push(caret);
        }
    }
    for reading in raw {
        if deny_reading(&reading, !prose) {
            return true;
        }
    }
    for reading in windows_deny_texts(text) {
        if deny_reading(&reading, !prose) {
            return true;
        }
    }
    false
}

pub fn windows_asks(text: &str) -> bool {
    windows_ask::windows_asks(text)
}
