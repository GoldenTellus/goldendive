//! Pipes and `>(...)` process substitution after a fetch.

use super::super::text::is_line_break;
use super::target::target_is_shell;

fn valid_pipe(chars: &[char], idx: usize) -> bool {
    if idx == 0 || idx + 1 >= chars.len() || chars[idx + 1] == '|' || chars[idx - 1] == '|' {
        return false;
    }
    if chars[idx - 1].is_whitespace() && idx >= 2 && chars[idx - 2] == '|' {
        return false;
    }
    true
}

fn fetch_has_arg(line: &str, fetch_end: usize, pipe_idx: usize) -> bool {
    let between = &line[fetch_end..pipe_idx];
    let trimmed = between.trim_start();
    !trimmed.is_empty()
        && !trimmed.starts_with('|')
        && between.chars().next().is_some_and(char::is_whitespace)
}

fn fetch_line_end(line: &str, fetch_end: usize) -> usize {
    line[fetch_end..]
        .char_indices()
        .find(|(_, ch)| is_line_break(*ch))
        .map(|(rel, _)| fetch_end + rel)
        .unwrap_or(line.len())
}

/// Pipes must follow the fetch on the same line; the target may follow a line
/// break (`curl http://x |\nsh`, `|\r\n/bin/sh`).
pub(super) fn pipes_deny(line: &str, fetch_end: usize) -> bool {
    let end = fetch_line_end(line, fetch_end);
    if end <= fetch_end {
        return false;
    }
    let chars: Vec<char> = line.chars().collect();
    let mut from = fetch_end;
    while let Some(rel) = line[from..end].find('|') {
        let pipe = from + rel;
        let pidx = line[..pipe].chars().count();
        if valid_pipe(&chars, pidx) {
            let has_arg = fetch_has_arg(line, fetch_end, pipe);
            // Bash's `|&` pipe operator: one immediately-following `&` belongs
            // to the operator (`|&&` leaves a leading `&` for target parsing).
            let mut target_start = pipe + 1;
            if line[target_start..].starts_with('&') && !line[target_start..].starts_with("&&") {
                target_start += 1;
            }
            if target_is_shell(&line[target_start..], has_arg) {
                return true;
            }
        }
        from = pipe + 1;
        if from >= end {
            break;
        }
    }
    false
}

pub(super) fn process_sub_after(line: &str, fetch_end: usize) -> bool {
    let end = fetch_line_end(line, fetch_end);
    let mut from = fetch_end;
    while from < end {
        let Some(rel) = line[from..end].find(">(") else {
            break;
        };
        let pos = from + rel;
        let start = pos + 2;
        let close = line[start..]
            .find(')')
            .map(|r| start + r)
            .unwrap_or(line.len());
        if target_is_shell(&line[start..close], false) {
            return true;
        }
        from = start;
        if from >= end {
            break;
        }
    }
    false
}
