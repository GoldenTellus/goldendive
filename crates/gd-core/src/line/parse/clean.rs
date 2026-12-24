//! Leading bullets/numbering/backticks, smart quotes and `verb(args)`.

use super::digits::digit_value;
use super::text::{is_space, strip};

pub(super) fn clean(line: &str) -> String {
    let normalized = normalize_smart_quotes(line);
    let trimmed = strip(&normalized);
    let prefixed = remove_prefix(trimmed);
    let trimmed = strip(prefixed.trim_end_matches('`'));
    rewrite_call(trimmed).unwrap_or_else(|| trimmed.to_string())
}

fn normalize_smart_quotes(line: &str) -> String {
    #[derive(Clone, Copy, PartialEq)]
    enum State {
        None,
        Double,
        Single,
        CurlyDouble,
        CurlySingle,
    }
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut state = State::None;
    let mut depth = 0i32;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        match state {
            State::Double | State::Single => {
                out.push(ch);
                if ch == '\\' && i + 1 < chars.len() {
                    out.push(chars[i + 1]);
                    i += 2;
                    continue;
                }
                if (state == State::Double && ch == '"') || (state == State::Single && ch == '\'') {
                    state = State::None;
                }
            }
            State::CurlyDouble => {
                if ch == '“' || ch == '„' {
                    depth += 1;
                    out.push(ch);
                } else if ch == '”' {
                    depth -= 1;
                    if depth == 0 {
                        state = State::None;
                        out.push('"');
                    } else {
                        out.push(ch);
                    }
                } else {
                    out.push(ch);
                }
            }
            State::CurlySingle => {
                if ch == '‘' {
                    depth += 1;
                    out.push(ch);
                } else if ch == '’' {
                    depth -= 1;
                    if depth == 0 {
                        state = State::None;
                        out.push('\'');
                    } else {
                        out.push(ch);
                    }
                } else {
                    out.push(ch);
                }
            }
            State::None => {
                let delim = i == 0 || matches!(chars[i - 1], ' ' | '\t' | ':' | '(' | ',' | '=');
                match ch {
                    '"' if delim => {
                        state = State::Double;
                        out.push(ch);
                    }
                    '\'' if delim => {
                        state = State::Single;
                        out.push(ch);
                    }
                    '“' | '„' if delim => {
                        state = State::CurlyDouble;
                        depth = 1;
                        out.push('"');
                    }
                    '‘' if delim => {
                        state = State::CurlySingle;
                        depth = 1;
                        out.push('\'');
                    }
                    '“' | '”' | '„' => out.push('"'),
                    '‘' | '’' => out.push('\''),
                    _ => out.push(ch),
                }
            }
        }
        i += 1;
    }
    out
}

fn remove_prefix(s: &str) -> &str {
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut i = 0;
    while i < chars.len() && is_space(chars[i].1) {
        i += 1;
    }
    let start = i;
    let is_bullet = |c: char| matches!(c, '-' | '*' | '•' | '>');
    if i < chars.len() && is_bullet(chars[i].1) {
        while i < chars.len() && is_bullet(chars[i].1) {
            i += 1;
        }
        while i < chars.len() && is_space(chars[i].1) {
            i += 1;
        }
    } else if i < chars.len() {
        let mut j = i;
        while j < chars.len() && digit_value(chars[j].1).is_some() {
            j += 1;
        }
        if j > i && j < chars.len() && matches!(chars[j].1, '.' | ')') {
            let mut k = j + 1;
            while k < chars.len() && is_space(chars[k].1) {
                k += 1;
            }
            if k > j + 1 {
                i = k;
            }
        }
        if i == start && chars.get(i).map(|p| p.1) == Some('`') {
            while i < chars.len() && chars[i].1 == '`' {
                i += 1;
            }
        }
    }
    if i >= chars.len() {
        ""
    } else {
        &s[chars[i].0..]
    }
}

fn rewrite_call(s: &str) -> Option<String> {
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() && (chars[i].is_ascii_alphabetic() || chars[i] == '_') {
        i += 1;
    }
    if i == 0 || chars.get(i) != Some(&'(') {
        return None;
    }
    let mut end = chars.len();
    if end > 0 && chars[end - 1] == ';' {
        end -= 1;
    }
    while end > 0 && is_space(chars[end - 1]) {
        end -= 1;
    }
    if end == 0 || chars[end - 1] != ')' {
        return None;
    }
    let body: String = chars[i + 1..end - 1].iter().collect();
    if body.contains('\n') {
        return None;
    }
    let verb: String = chars[..i].iter().collect();
    Some(format!("{verb} {body}"))
}
