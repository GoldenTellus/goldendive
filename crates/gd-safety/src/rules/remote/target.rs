//! What runs after a pipe (`sh`, wrappers, stdin-reading interpreters).

use super::interp::{base_token, interp_kind, interp_reads_stdin, is_stdin_marker};

const SHELLS: [&str; 11] = [
    "sh", "bash", "zsh", "dash", "ksh", "ash", "csh", "tcsh", "mksh", "yash", "fish",
];
const WRAPPERS: [&str; 19] = [
    "env",
    "command",
    "exec",
    "nohup",
    "xargs",
    "busybox",
    "nice",
    "setsid",
    "time",
    "stdbuf",
    "timeout",
    "sudo",
    "doas",
    "caffeinate",
    "unbuffer",
    "arch",
    "ionice",
    "chrt",
    "flock",
];

pub(super) fn tokens(segment: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in segment.chars() {
        if ch.is_whitespace() || matches!(ch, ';' | '&' | '|' | '(' | ')' | '`') {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn is_shell_base(base: &str) -> bool {
    SHELLS.iter().any(|candidate| {
        base.strip_prefix(candidate).is_some_and(|rest| {
            rest.is_empty()
                || !rest
                    .chars()
                    .next()
                    .is_some_and(super::super::text::is_word_char)
        })
    })
}

fn is_shell_token(token: &str) -> bool {
    if is_shell_base(&base_token(token)) {
        return true;
    }
    let low = token.to_ascii_lowercase();
    low.contains("$shell") || low.contains("${shell}")
}

fn is_wrapper(token: &str) -> bool {
    WRAPPERS.contains(&base_token(token).as_str())
}

fn source_stdin(toks: &[String]) -> bool {
    toks.len() >= 2
        && (base_token(&toks[0]) == "source" || base_token(&toks[0]) == ".")
        && is_stdin_marker(&toks[1])
}

pub(super) fn target_is_shell(segment: &str, fetch_has_arg: bool) -> bool {
    let trimmed = segment.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '(' | '{'));
    if matches!(trimmed.chars().next(), Some('|' | '&' | ';' | '#')) {
        return false;
    }
    let low = trimmed.to_ascii_lowercase();
    if low.starts_with("$shell") || low.starts_with("${shell}") {
        return true;
    }
    let toks = tokens(trimmed);
    if toks.is_empty() {
        return false;
    }
    if source_stdin(&toks) {
        return true;
    }
    let first = base_token(&toks[0]);
    if is_shell_base(&first) {
        return true;
    }
    if let Some(kind) = interp_kind(&toks[0]) {
        return fetch_has_arg && interp_reads_stdin(&toks[1..], kind);
    }
    if !is_wrapper(&toks[0]) {
        return false;
    }
    for (idx, token) in toks.iter().enumerate().skip(1) {
        if is_shell_token(token) {
            return true;
        }
        if let Some(kind) = interp_kind(token) {
            if fetch_has_arg && interp_reads_stdin(&toks[idx + 1..], kind) {
                return true;
            }
        }
    }
    false
}
