//! Windows deny normalization (`^`, quotes, variables, built calls).

use super::reader::{is_combining_mark, is_invisible};
use super::text::strip_bare_quotes;

pub(super) fn marks_removed(text: &str) -> String {
    text.chars()
        .filter(|c| !is_invisible(*c) && !is_combining_mark(*c))
        .collect()
}

fn strip_caret_before_word(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '^' || c == '`' {
            let prev = if i > 0 { Some(chars[i - 1]) } else { None };
            let blocked = prev.is_some_and(|p| matches!(p, '"' | '\'' | '/')) && c == '^';
            if !blocked
                && chars
                    .get(i + 1)
                    .is_some_and(|n| n.is_ascii_alphanumeric() || matches!(n, '_' | '.' | '-'))
            {
                i += 1;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

pub(super) fn caret_quote_reading(text: &str) -> String {
    let mut out = text.replace("^\r\n", "").replace("`\r\n", " ");
    out = strip_bare_quotes(&out);
    let chars: Vec<char> = out.chars().collect();
    let mut cmd_quote = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '/' && i + 2 < chars.len() && matches!(chars[i + 1], 'c' | 'C' | 'k' | 'K') {
            let mut j = i + 2;
            while j < chars.len() && chars[j] == ' ' {
                j += 1;
            }
            if chars.get(j) == Some(&'"') && chars.get(j + 1) == Some(&'^') {
                cmd_quote.push_str(&chars[i..=j].iter().collect::<String>());
                i = j + 2;
                continue;
            }
        }
        cmd_quote.push(chars[i]);
        i += 1;
    }
    strip_caret_before_word(&cmd_quote)
}

fn strip_vars_touching_letter(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '%' || c == '!' {
            let mut j = i + 1;
            let mut closed = None;
            while j < chars.len() {
                if chars[j] == c {
                    closed = Some(j);
                    break;
                }
                if chars[j].is_whitespace() || matches!(chars[j], ';' | '&' | '|') {
                    break;
                }
                j += 1;
            }
            if let Some(end) = closed {
                let before_letter = i > 0 && chars[i - 1].is_ascii_alphabetic();
                let after_letter = chars.get(end + 1).is_some_and(|n| n.is_ascii_alphabetic());
                if before_letter || after_letter {
                    i = end + 1;
                    continue;
                }
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

fn expand_built_calls(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if matches!(chars[i], '&' | '.') {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if chars.get(j) == Some(&'(') {
                let mut parts: Vec<String> = Vec::new();
                let mut k = j + 1;
                let mut ok = true;
                while k < chars.len() {
                    while k < chars.len() && (chars[k].is_whitespace() || chars[k] == '+') {
                        k += 1;
                    }
                    if chars.get(k) == Some(&')') {
                        k += 1;
                        break;
                    }
                    let q = chars.get(k).copied();
                    if q.is_some_and(|c| c == '\'' || c == '"') {
                        let mut e = k + 1;
                        while e < chars.len() && chars[e] != q.unwrap() {
                            e += 1;
                        }
                        if e < chars.len() {
                            parts.push(chars[k + 1..e].iter().collect());
                            k = e + 1;
                            continue;
                        }
                    }
                    ok = false;
                    break;
                }
                if ok && !parts.is_empty() {
                    out.push(chars[i]);
                    out.push(' ');
                    out.push_str(&parts.concat());
                    i = k;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub(super) fn normalize_windows_for_deny(text: &str, expand: bool) -> String {
    let mut out = text.replace("^\r\n", "").replace("`\r\n", " ");
    if expand {
        out = expand_built_calls(&out);
    }
    out = strip_bare_quotes(&out);
    let chars: Vec<char> = out.chars().collect();
    let mut quoted = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '/'
            && chars
                .get(i + 1)
                .is_some_and(|c| matches!(c, 'c' | 'C' | 'k' | 'K'))
        {
            let mut j = i + 2;
            while j < chars.len() && chars[j] == ' ' {
                j += 1;
            }
            if chars.get(j) == Some(&'"') && chars.get(j + 1) == Some(&'^') {
                quoted.push_str(&chars[i..=j].iter().collect::<String>());
                i = j + 2;
                continue;
            }
        }
        quoted.push(chars[i]);
        i += 1;
    }
    let stripped = strip_caret_before_word(&quoted);
    if expand {
        strip_vars_touching_letter(&stripped)
    } else {
        stripped
    }
}

pub(super) fn windows_deny_texts(text: &str) -> Vec<String> {
    let normalized = normalize_windows_for_deny(text, false);
    let expanded = normalize_windows_for_deny(text, true);
    let mut out = Vec::new();
    for t in [text.to_string(), normalized, expanded] {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out
}
