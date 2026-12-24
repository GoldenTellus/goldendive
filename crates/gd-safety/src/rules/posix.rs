//! POSIX shell-text hard-deny rules (`DENY_TEXT` and `normalize_for_deny`).

use super::ansi_c;
use super::remote;
use super::text::{contains_word, is_line_break, strip_bare_quotes, strip_shell_backslashes};

/// `join_continuations`: a backslash before a line break joins the lines with
/// nothing between them (`su\` Return `do` is `sudo`).
pub fn join_continuations(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' {
            if i + 2 < chars.len() && chars[i + 1] == '\r' && chars[i + 2] == '\n' {
                i += 3;
                continue;
            }
            if i + 1 < chars.len() && is_line_break(chars[i + 1]) {
                i += 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn backslash_breaks_to_space(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' {
            if i + 2 < chars.len() && chars[i + 1] == '\r' && chars[i + 2] == '\n' {
                out.push(' ');
                i += 3;
                continue;
            }
            if i + 1 < chars.len() && is_line_break(chars[i + 1]) {
                out.push(' ');
                i += 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// The distinct readings `DENY_TEXT` checks: raw, `$IFS` expanded, `$'...'`
/// decoded, quotes around bare words dropped, and a backslash before a shell
/// word character dropped.
pub fn normalize_for_deny(text: &str) -> Vec<String> {
    if !text.contains(['$', '\'', '"', '\\']) {
        return vec![text.to_string()];
    }
    let base = backslash_breaks_to_space(&text.replace("${IFS}", " ").replace("$IFS", " "));
    let mut readings = vec![base.clone()];
    if base.contains("$'") || base.contains("$\"") {
        for cut in [true, false] {
            readings.push(ansi_c::decode_ansi_c(&base, cut));
        }
    }
    let mut done: Vec<String> = Vec::new();
    for reading in readings {
        let value = strip_shell_backslashes(&strip_bare_quotes(&reading));
        if !done.contains(&value) {
            done.push(value);
        }
    }
    done
}

fn rm_flag_deny(low: &str) -> bool {
    let bytes = low.as_bytes();
    let mut from = 0;
    while let Some(rel) = low[from..].find("rm") {
        let mut i = from + rel + 2;
        from = i;
        let mut space = false;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
            space = true;
        }
        if !space || i >= bytes.len() || bytes[i] != b'-' {
            continue;
        }
        i += 1;
        let mut flags = String::new();
        while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
            flags.push(bytes[i] as char);
            i += 1;
        }
        let r = flags.find('r');
        let f = flags.find('f');
        if let (Some(r), Some(f)) = (r, f) {
            if r != f {
                return true;
            }
        }
    }
    false
}

fn word_then_space_then(low: &str, word: &str, tail: &str) -> bool {
    let mut from = 0;
    while let Some(pos) = super::text::find_word(&low[from..], word) {
        let mut i = from + pos + word.len();
        let mut space = false;
        while i < low.len() && low.as_bytes()[i].is_ascii_whitespace() {
            i += 1;
            space = true;
        }
        if space && low[i..].starts_with(tail) {
            return true;
        }
        from = i.max(from + pos + word.len());
        if from >= low.len() {
            break;
        }
    }
    false
}

fn dd_if(low: &str) -> bool {
    let mut from = 0;
    while let Some(pos) = super::text::find_word(&low[from..], "dd") {
        let mut i = from + pos + 2;
        while i < low.len() && low.as_bytes()[i].is_ascii_whitespace() {
            i += 1;
        }
        if low[i..].starts_with("if=") {
            return true;
        }
        from = i.max(from + pos + 2);
        if from >= low.len() {
            break;
        }
    }
    false
}

fn fork_bomb(low: &str) -> bool {
    let mut from = 0;
    while let Some(pos) = low[from..].find(":()") {
        let mut i = from + pos + 3;
        while i < low.len() && low.as_bytes()[i].is_ascii_whitespace() {
            i += 1;
        }
        if low[i..].starts_with('{') {
            return true;
        }
        from = from + pos + 3;
        if from >= low.len() {
            break;
        }
    }
    false
}

fn deny_text(text: &str) -> bool {
    let low = text.to_lowercase();
    rm_flag_deny(&low)
        || contains_word(&low, "sudo")
        || contains_word(&low, "mkfs")
        || dd_if(&low)
        || fork_bomb(&low)
        || word_then_space_then(&low, "diskutil", "erase")
        || word_then_space_then(&low, "csrutil", "disable")
}

/// The POSIX text deny check against every reading and the shell's joined view.
pub fn denies(text: &str) -> bool {
    let joined = join_continuations(text);
    let mut readings = normalize_for_deny(text);
    if joined != text {
        readings.extend(normalize_for_deny(&joined));
    }
    readings
        .iter()
        .any(|reading| deny_text(reading) || remote::remote_script_denies(reading))
}
