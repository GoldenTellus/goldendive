use serde_json::Value;

use crate::line::types::{Command, ParsedLine, Rejected};

pub(super) const MAX_WAIT_MS: u64 = 10_000;
pub(super) const MAX_TYPE_CHARS: usize = 2_000;
pub(super) const MAX_POINT_CHARS: usize = 200;
pub(super) const MAX_OPEN_CHARS: usize = 200;
pub(super) const MAX_LABEL_CHARS: usize = 120;
pub(super) const MAX_ELEMENT_ID: u32 = 100_000;

pub(super) fn command(verb: &str, args: Value, line: &str, index: usize) -> ParsedLine {
    ParsedLine::Command(Command {
        verb: verb.into(),
        args,
        line: line.into(),
        index,
    })
}

pub(super) fn reject(raw: &str, reason: &str, index: usize) -> ParsedLine {
    ParsedLine::Rejected(Rejected {
        raw: raw.into(),
        reason: reason.into(),
        index,
    })
}

pub(super) fn in_bounds(x: i64, y: i64, width: Option<u32>, height: Option<u32>) -> bool {
    if x < 0 || y < 0 {
        return false;
    }
    match (width, height) {
        (Some(w), Some(h)) => x < i64::from(w) && y < i64::from(h),
        _ => true,
    }
}

pub(super) fn clean(line: &str) -> String {
    let mut s = line.trim();
    while let Some(stripped) = s.strip_prefix(['-', '*', '•']) {
        s = stripped.trim_start();
    }
    if let Some(dot) = s.find(['.', ')']) {
        if dot > 0 && s[..dot].chars().all(|c| c.is_ascii_digit()) {
            s = s[dot + 1..].trim_start();
        }
    }
    s.trim_matches('`').trim().replace(['“', '”'], "\"")
}

pub(super) fn split_verb(s: &str) -> Option<(String, &str)> {
    let Some(end) = s.find(|c: char| !c.is_ascii_alphabetic() && c != '_') else {
        return if s.is_empty() {
            None
        } else {
            Some((s.to_string(), ""))
        };
    };
    if end == 0 {
        // verb followed directly by non-space (e.g. click(1,2))
        let end2 = s
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(s.len());
        if end2 == 0 {
            return None;
        }
        let rest = &s[end2..];
        return Some((
            s[..end2].to_string(),
            rest.trim_start_matches(['(', ' ', ':']),
        ));
    }
    Some((s[..end].to_string(), &s[end..]))
}

pub(super) fn alias(verb: &str) -> String {
    match verb {
        "doubleclick" | "double_click" | "dblclick" => "double",
        "rightclick" | "right_click" => "click",
        "mouse_move" | "hover" => "move",
        "key" | "hotkey" | "keypress" => "press",
        "sleep" => "wait",
        "finish" => "done",
        "write" => "type",
        "rect" | "rectangle" => "box",
        "oval" => "ellipse",
        "polyline" => "stroke",
        "highlighter" => "marker",
        "badge" => "step",
        "eraser" => "erase",
        "callout" => "card",
        other => other,
    }
    .to_string()
}

pub(super) fn starts_number(s: &str) -> bool {
    let t = s.trim_start();
    t.starts_with(|c: char| c.is_ascii_digit() || c == '-')
}

pub(super) fn is_quoted(s: &str) -> bool {
    let t = s.trim();
    t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
}

pub(super) fn unquote(s: &str) -> Result<String, ()> {
    let t = s.trim();
    let body = t.strip_prefix(':').map(str::trim_start).unwrap_or(t);
    if body.is_empty() {
        return Ok(String::new());
    }
    if let Some(inner) = body.strip_prefix('"') {
        let Some(inner) = inner.strip_suffix('"') else {
            return Err(());
        };
        return unescape(inner);
    }
    if let Some(inner) = body.strip_prefix('\'') {
        let Some(inner) = inner.strip_suffix('\'') else {
            return Err(());
        };
        return unescape(inner);
    }
    if body.contains('"') {
        return Err(());
    }
    Ok(body.to_string())
}

fn unescape(s: &str) -> Result<String, ()> {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => return Err(()),
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

pub(super) fn parse_label(tail: &str) -> Option<String> {
    let t = tail.trim().trim_start_matches(':').trim();
    if t.is_empty() {
        return Some(String::new());
    }
    let inner = unquote(t).ok()?;
    if !is_quoted(t) || inner.chars().count() > MAX_LABEL_CHARS {
        return None;
    }
    Some(inner)
}
