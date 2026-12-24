//! Shared text helpers: line breaks, word boundaries, and shell quote stripping.

pub(crate) const LINE_BREAKS: [char; 11] = [
    '\n', '\r', '\u{0003}', '\u{000b}', '\u{000c}', '\u{001c}', '\u{001d}', '\u{001e}', '\u{0085}',
    '\u{2028}', '\u{2029}',
];

pub fn is_line_break(c: char) -> bool {
    LINE_BREAKS.contains(&c)
}

pub fn has_line_break(text: &str) -> bool {
    text.chars().any(is_line_break)
}

pub fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Lowercased trimmed view of a command line (keeps existing Rust behavior).
pub fn normalize_line(line: &str) -> String {
    line.trim().to_ascii_lowercase()
}

/// Word-boundary check matching Python's `\b` for the ASCII-ish words used here.
pub fn contains_word(text: &str, word: &str) -> bool {
    let mut from = 0;
    while let Some(rel) = text[from..].find(word) {
        let start = from + rel;
        let end = start + word.len();
        let before = text[..start].chars().next_back();
        let after = text[end..].chars().next();
        if !before.is_some_and(is_word_char) && !after.is_some_and(is_word_char) {
            return true;
        }
        from = start + word.chars().next().map_or(1, char::len_utf8);
        if from >= text.len() {
            break;
        }
    }
    false
}

pub fn find_word(text: &str, word: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(rel) = text[from..].find(word) {
        let start = from + rel;
        let end = start + word.len();
        let before = text[..start].chars().next_back();
        let after = text[end..].chars().next();
        if !before.is_some_and(is_word_char) && !after.is_some_and(is_word_char) {
            return Some(start);
        }
        from = start + word.chars().next().map_or(1, char::len_utf8);
        if from >= text.len() {
            break;
        }
    }
    None
}

/// Remove shell quotes around a bare word (`ba''sh`, `s"u"do`) and a backslash
/// before a letter/digit/./-// (shared by POSIX and Windows normalization).
pub fn strip_bare_quotes(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' || c == '"' {
            let mut j = i + 1;
            while j < chars.len() && chars[j] != c {
                j += 1;
            }
            if j < chars.len() {
                let inner: String = chars[i + 1..j].iter().collect();
                if inner
                    .chars()
                    .all(|x| x.is_ascii_alphanumeric() || "._/-".contains(x))
                {
                    out.push_str(&inner);
                    i = j + 1;
                    continue;
                }
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

pub fn strip_shell_backslashes(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            let n = chars[i + 1];
            if n.is_ascii_alphanumeric() || matches!(n, '.' | '/' | '-') {
                out.push(n);
                i += 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}
