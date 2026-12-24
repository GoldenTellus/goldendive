//! Typed Freefall/StarDive/Seeddive agent launches (upstream #63).

use super::agent_flags::checks_off;
use super::posix;
use super::text::LINE_BREAKS;

const AGENTS: [&str; 3] = ["freefall", "stardive", "seeddive"];
const VERBS: [&str; 4] = ["run", "serve", "connect", "mcp"];

fn token_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start: Option<usize> = None;
    for (idx, ch) in text.char_indices() {
        let sep = ch.is_whitespace()
            || LINE_BREAKS.contains(&ch)
            || matches!(ch, ';' | '&' | '|' | '(' | ')' | '`' | '\'' | '"');
        if sep {
            if let Some(s) = start.take() {
                spans.push((s, idx));
            }
        } else if start.is_none() {
            start = Some(idx);
        }
    }
    if let Some(s) = start {
        spans.push((s, text.len()));
    }
    spans
}

fn program_base(token: &str) -> String {
    let t = token.trim_matches(|c| c == '\'' || c == '"');
    let base = t.rsplit(['/', '\\']).next().unwrap_or(t);
    let base = base.strip_suffix(".exe").unwrap_or(base);
    let base = base.strip_suffix(".com").unwrap_or(base);
    let lower = base.to_ascii_lowercase();
    lower.strip_suffix("-client").unwrap_or(&lower).to_string()
}

fn is_agent_program(token: &str) -> bool {
    AGENTS.contains(&program_base(token).as_str())
}

fn is_python(token: &str) -> bool {
    let base = program_base(token);
    base == "py"
        || base
            .strip_prefix("python")
            .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit() || c == '.'))
}

fn at_command_position(text: &str, start: usize) -> bool {
    let bytes = text.as_bytes();
    let mut j = start;
    while j > 0 {
        let prev = text[..j].chars().next_back().unwrap_or('\0');
        if matches!(prev, ' ' | '\t' | '\'' | '"' | '(' | '`') || prev.is_whitespace() {
            j -= prev.len_utf8();
        } else {
            break;
        }
    }
    if j == 0 {
        return true;
    }
    let prev = text[..j].chars().next_back().unwrap_or('\0');
    if matches!(prev, ';' | '&' | '|') || LINE_BREAKS.contains(&prev) {
        return true;
    }
    if prev == '$' && bytes.get(j) == Some(&b'(') {
        return true;
    }
    text[j..start].chars().any(|c| LINE_BREAKS.contains(&c))
}

fn command_end(text: &str, from: usize) -> usize {
    let mut quote: Option<char> = None;
    for (rel, ch) in text[from..].char_indices() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            ';' | '&' | '|' | '`' | ')' => return from + rel,
            c if LINE_BREAKS.contains(&c) => return from + rel,
            _ => {}
        }
    }
    text.len()
}

fn scan(text: &str) -> Option<&'static str> {
    let spans = token_spans(text);
    let mut found = None;
    for (idx, &(start, end)) in spans.iter().enumerate() {
        let token = &text[start..end];
        if !VERBS.contains(&token) {
            continue;
        }
        // next char must end the word (tokenizer already split separators)
        let Some(&(pstart, pend)) = idx.checked_sub(1).and_then(|p| spans.get(p)) else {
            continue;
        };
        let prev = &text[pstart..pend];
        let (mut match_start, ok) = if is_agent_program(prev) {
            if idx >= 3 {
                let p2 = &text[spans[idx - 2].0..spans[idx - 2].1];
                let p3 = &text[spans[idx - 3].0..spans[idx - 3].1];
                if p2 == "-m" && is_python(p3) {
                    (spans[idx - 3].0, true)
                } else {
                    (pstart, true)
                }
            } else {
                (pstart, true)
            }
        } else {
            (pstart, false)
        };
        if !ok {
            continue;
        }
        // include a leading path prefix in the program token
        match_start = include_path_prefix(text, match_start);
        let end_idx = command_end(text, end);
        let args = &text[end..end_idx];
        if checks_off(args) && at_command_position(text, match_start) {
            return Some("deny");
        }
        found = Some("confirm");
    }
    found
}

fn include_path_prefix(text: &str, start: usize) -> usize {
    let mut j = start;
    while j > 0 {
        let ch = text[..j].chars().next_back().unwrap_or('\0');
        if ch.is_ascii_alphanumeric()
            || matches!(
                ch,
                '_' | '.' | '~' | ':' | '%' | '$' | '/' | '\\' | '-' | '\'' | '"'
            )
        {
            j -= ch.len_utf8();
        } else {
            break;
        }
    }
    j
}

/// `"deny"` when checks are off at a command position, `"confirm"` for any
/// agent launch, else `None`.
pub fn starts_freefall_agent(text: &str) -> Option<&'static str> {
    let mut readings: Vec<String> = Vec::new();
    for base in [text.to_string(), posix::join_continuations(text)] {
        readings.push(base.clone());
        for norm in posix::normalize_for_deny(&base) {
            readings.push(posix::join_continuations(&norm));
        }
    }
    readings.dedup();
    let mut verdict = None;
    for reading in readings {
        if let Some(found) = scan(&reading) {
            if found == "deny" {
                return Some("deny");
            }
            verdict = Some("confirm");
        }
    }
    verdict
}
