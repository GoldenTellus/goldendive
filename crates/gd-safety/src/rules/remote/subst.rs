//! Shell/interpreter substitutions that run a fetched script.

use super::interp::interp_kind;
use super::target::tokens;
use crate::rules::text::contains_word;

const SHELLS: [&str; 11] = [
    "sh", "bash", "zsh", "dash", "ksh", "ash", "csh", "tcsh", "mksh", "yash", "fish",
];

fn shell_starter(prefix: &str) -> bool {
    let low = prefix.to_ascii_lowercase();
    if SHELLS.iter().any(|s| contains_word(&low, s))
        || contains_word(&low, "eval")
        || contains_word(&low, "source")
    {
        return true;
    }
    let chars: Vec<char> = prefix.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        if ch == '.' {
            let before_ok = i == 0
                || chars[i - 1].is_whitespace()
                || matches!(chars[i - 1], ';' | '&' | '|' | '(');
            let after_ok = chars.get(i + 1).is_some_and(|c| c.is_whitespace());
            if before_ok && after_ok {
                return true;
            }
        }
    }
    false
}

fn interp_run_prefix(prefix: &str) -> bool {
    let toks = tokens(prefix);
    for (idx, token) in toks.iter().enumerate() {
        if interp_kind(token).is_some() {
            return toks[idx + 1..].iter().all(|t| {
                let stripped = t.trim_matches(|c| c == '"' || c == '\'');
                stripped.is_empty()
                    || stripped.starts_with('-')
                    || matches!(stripped, "<" | "<<" | "<<<" | ">" | ">>")
            });
        }
    }
    false
}

pub(super) fn substitution_before(line: &str, fetch_start: usize) -> bool {
    let before = &line[..fetch_start];
    let mut opens: Vec<usize> = Vec::new();
    for needle in ["$(", "<(", "=("] {
        if let Some(pos) = before.rfind(needle) {
            opens.push(pos);
        }
    }
    if let Some(pos) = before.rfind('`') {
        if line[fetch_start..].contains('`') {
            opens.push(pos);
        }
    }
    for open in opens {
        let seg_start = before[..open]
            .rfind(&[';', '&', '|', '\n', '\r'][..])
            .map(|i| i + 1)
            .unwrap_or(0);
        let prefix = &before[seg_start..open];
        if shell_starter(prefix) || interp_run_prefix(prefix) {
            return true;
        }
    }
    false
}
