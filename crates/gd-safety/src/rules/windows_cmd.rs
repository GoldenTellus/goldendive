//! Windows dangerous command positions and command-word checks.

use super::text::{contains_word, is_line_break};

const DANGEROUS: [&str; 26] = [
    "del",
    "erase",
    "rd",
    "rmdir",
    "deltree",
    "diskpart",
    "shutdown",
    "taskkill",
    "bcdedit",
    "remove-item",
    "ri",
    "rm",
    "clear-disk",
    "initialize-disk",
    "format-volume",
    "remove-partition",
    "remove-volume",
    "stop-computer",
    "restart-computer",
    "stop-process",
    "invoke-expression",
    "iex",
    "format",
    "sc",
    "reg",
    "vssadmin",
];

fn command_context(text: &str, idx: usize, allow_start: bool) -> bool {
    let prefix = &text[..idx];
    let trimmed = prefix.trim_end();
    if let Some(prev) = trimmed.chars().next_back() {
        if matches!(
            prev,
            ';' | '&' | '|' | '(' | '{' | '\'' | '"' | '\r' | '\n' | '='
        ) {
            return true;
        }
    } else {
        return true;
    }
    let seg_start = trimmed
        .rfind([';', '&', '|', '\n', '\r'])
        .map(|i| i + 1)
        .unwrap_or(0);
    let seg = trimmed[seg_start..].to_lowercase();
    let shells = ["cmd", "powershell", "pwsh", "comspec"];
    if shells.iter().any(|s| contains_word(&seg, s)) {
        return true;
    }
    if contains_word(&seg, "call") || contains_word(&seg, "do") || contains_word(&seg, "else") {
        return true;
    }
    if allow_start
        && (contains_word(&seg, "start-process")
            || contains_word(&seg, "saps")
            || contains_word(&seg, "start"))
    {
        return true;
    }
    false
}

fn token_list(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (idx, ch) in text.char_indices() {
        let sep = ch.is_whitespace()
            || is_line_break(ch)
            || matches!(
                ch,
                ';' | '&' | '|' | '(' | ')' | '{' | '}' | '<' | '>' | '\'' | '"' | ',' | '='
            );
        if sep {
            if let Some(s) = start.take() {
                out.push((s, idx));
            }
        } else if start.is_none() {
            start = Some(idx);
        }
    }
    if let Some(s) = start {
        out.push((s, text.len()));
    }
    out
}

fn token_base(token: &str) -> String {
    let base = token.rsplit(['\\', '/']).next().unwrap_or(token);
    let lower = base.to_ascii_lowercase();
    let lower = lower.strip_suffix(".exe").unwrap_or(&lower);
    lower.strip_suffix(".com").unwrap_or(lower).to_string()
}

fn dangerous_candidate(text: &str, start: usize, end: usize, allow_start: bool) -> bool {
    let token = &text[start..end];
    let base = token_base(token);
    if !DANGEROUS.contains(&base.as_str()) && base != "cipher" && base != "wmic" {
        return false;
    }
    if !command_context(text, start, allow_start) {
        return false;
    }
    let after = text[end..].trim_start_matches(' ');
    match base.as_str() {
        "format" => after.starts_with('/') || (after.as_bytes().get(1) == Some(&b':')),
        "sc" => after.to_ascii_lowercase().starts_with("delete"),
        "reg" => {
            let low = after.to_ascii_lowercase();
            ["delete", "import", "restore"]
                .iter()
                .any(|w| low.starts_with(w))
        }
        "vssadmin" => after.to_ascii_lowercase().starts_with("delete"),
        "cipher" => after.to_ascii_lowercase().starts_with("/w"),
        "wmic" => {
            let low = text[end..]
                .split([';', '&', '|', '\n', '\r'])
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            low.contains("shadowcopy") && contains_word(&low, "delete")
        }
        _ => true,
    }
}

pub(super) fn dangerous_command(text: &str, allow_start: bool) -> bool {
    for (start, end) in token_list(text) {
        if dangerous_candidate(text, start, end, allow_start) {
            return true;
        }
    }
    if let Some(pos) = text.to_ascii_lowercase().find("[scriptblock]::create") {
        if command_context(text, pos, allow_start) {
            let after = &text[pos + "[scriptblock]::create".len()..];
            if after.trim_start().starts_with('(') {
                return true;
            }
        }
    }
    false
}
