//! Markdown links and autolinks in drawn text become their plain text.

use super::super::text::is_space;

/// Strip `[text](url)` links, then `<scheme:...>` autolinks.
pub(crate) fn strip_links(text: &str) -> String {
    strip_auto(&strip_md(text))
}

fn strip_md(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' {
            if let Some((close, end)) = md_end(&chars, i) {
                for c in &chars[i + 1..close] {
                    out.push(*c);
                }
                i = end;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// `[` at `i`: returns (index of `]`, index after `)`) or None.
fn md_end(chars: &[char], i: usize) -> Option<(usize, usize)> {
    let mut j = i + 1;
    while j < chars.len() && chars[j] != ']' {
        if chars[j] == '\n' {
            return None;
        }
        j += 1;
    }
    if j >= chars.len() || chars.get(j + 1) != Some(&'(') {
        return None;
    }
    let mut k = j + 2;
    while k < chars.len() && chars[k] != ')' {
        if chars[k] == '\n' {
            return None;
        }
        k += 1;
    }
    if k >= chars.len() {
        return None;
    }
    Some((j, k + 1))
}

fn strip_auto(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '<' {
            if let Some(end) = auto_end(&chars, i) {
                for c in &chars[i + 1..end] {
                    out.push(*c);
                }
                i = end + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn auto_end(chars: &[char], i: usize) -> Option<usize> {
    let mut j = i + 1;
    if j >= chars.len() || !chars[j].is_ascii_alphabetic() {
        return None;
    }
    j += 1;
    while j < chars.len()
        && (chars[j].is_ascii_alphanumeric() || matches!(chars[j], '+' | '.' | '-'))
    {
        j += 1;
    }
    if j >= chars.len() || chars[j] != ':' {
        return None;
    }
    j += 1;
    while j < chars.len() && chars[j] != '>' && !is_space(chars[j]) {
        j += 1;
    }
    (j < chars.len() && chars[j] == '>').then_some(j)
}
