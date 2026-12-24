//! Pipe chains and `>(...)` process substitution after a fetch.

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

fn next_char_idx(text: &str, byte_idx: usize) -> Option<usize> {
    text[byte_idx..]
        .chars()
        .next()
        .map(|c| byte_idx + c.len_utf8())
}

fn fetch_has_arg(line: &str, fetch_end: usize, pipe_idx: usize) -> bool {
    let between = &line[fetch_end..pipe_idx];
    let trimmed = between.trim_start();
    !trimmed.is_empty()
        && !trimmed.starts_with('|')
        && between.chars().next().is_some_and(char::is_whitespace)
}

pub(super) fn pipe_chain(line: &str, fetch_end: usize, pipe_idx: usize) -> bool {
    let chars: Vec<char> = line.chars().collect();
    let byte_to_char = |b: usize| line[..b].chars().count();
    let mut pipe_byte = pipe_idx;
    let has_arg = fetch_has_arg(line, fetch_end, pipe_idx);
    loop {
        let pidx = byte_to_char(pipe_byte);
        if !valid_pipe(&chars, pidx) {
            return false;
        }
        let after = next_char_idx(line, pipe_byte).unwrap_or(line.len());
        let next_pipe = line[after..].find('|').map(|rel| after + rel);
        let seg_end = next_pipe.unwrap_or(line.len());
        if target_is_shell(&line[after..seg_end], has_arg) {
            return true;
        }
        let Some(np) = next_pipe else {
            return false;
        };
        let npidx = byte_to_char(np);
        if !valid_pipe(&chars, npidx) {
            return false;
        }
        // `| |` (empty segment) breaks the chain (Markdown tables).
        if line[after..np].trim().is_empty() {
            return false;
        }
        pipe_byte = np;
    }
}

pub(super) fn process_sub_after(line: &str, fetch_end: usize) -> bool {
    let mut from = fetch_end;
    while let Some(rel) = line[from..].find(">(") {
        let pos = from + rel;
        let start = pos + 2;
        let end = line[start..]
            .find(')')
            .map(|r| start + r)
            .unwrap_or(line.len());
        if target_is_shell(&line[start..end], false) {
            return true;
        }
        from = start;
        if from >= line.len() {
            break;
        }
    }
    false
}
