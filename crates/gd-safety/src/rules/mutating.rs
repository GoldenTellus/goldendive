//! Read-only mode classification (scope B-01 / SD-41).

use super::text::normalize_line;

/// Commands that never mutate desktop state and remain available in readonly mode.
pub fn readonly_allows(line: &str) -> bool {
    let n = normalize_line(line);
    [
        "say", "done", "note", "task", "wait", "inspect", "point", "draw", "answer", "clear",
        "erase", "ask",
    ]
    .iter()
    .any(|v| n == *v || n.starts_with(&format!("{v} ")))
}

pub fn is_mutating(line: &str) -> bool {
    !readonly_allows(line)
}
