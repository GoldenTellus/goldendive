//! Low-level scanning helpers for [`super::redact::MemoryRedactor`].

pub(super) const SECRET_PREFIXES: &[&str] = &[
    "sk-",
    "sk_",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "akia",
    "eyj",
    "xoxb-",
    "xoxp-",
    "glpat-",
    "aiza",
];

pub(super) fn matches_keyword(chars: &[char], start: usize, keyword: &[char]) -> bool {
    if start + keyword.len() > chars.len() {
        return false;
    }
    for (offset, kw) in keyword.iter().enumerate() {
        let got = chars[start + offset];
        if kw.is_ascii() {
            if !got.eq_ignore_ascii_case(kw) {
                return false;
            }
        } else if got != *kw {
            return false;
        }
    }
    let after = chars.get(start + keyword.len());
    !matches!(
        after,
        Some(c) if keyword.last().is_some_and(|k| k.is_ascii()) && is_ascii_word_char(*c)
    )
}

pub(super) fn matches_word_ci(chars: &[char], start: usize, word: &str) -> bool {
    let w: Vec<char> = word.chars().collect();
    if !matches_keyword(chars, start, &w) {
        return false;
    }
    !chars
        .get(start + w.len())
        .is_some_and(|c| is_ascii_word_char(*c))
}

pub(super) fn equals_word_ci(chars: &[char], start: usize, end: usize, word: &str) -> bool {
    let slice: String = chars[start..end].iter().collect();
    slice.eq_ignore_ascii_case(word)
}

pub(super) fn match_separator_word(chars: &[char], start: usize) -> Option<usize> {
    const WORDS: &[&str] = &["is", "是", "为", "填", "输入", "equals"];
    WORDS
        .iter()
        .find(|word| matches_word_ci(chars, start, word))
        .map(|word| word.chars().count())
}

pub(super) fn skip_ws(chars: &[char], mut i: usize) -> usize {
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    i
}

pub(super) fn is_ascii_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

pub(super) fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '+' | '=' | '@' | '~')
}

pub(super) fn starts_secret_prefix(chars: &[char], i: usize) -> bool {
    SECRET_PREFIXES.iter().any(|prefix| {
        let p: Vec<char> = prefix.chars().collect();
        chars.len() >= i + p.len()
            && chars[i..i + p.len()]
                .iter()
                .zip(&p)
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
    })
}

pub(super) fn token_end(chars: &[char], start: usize) -> usize {
    let mut i = start;
    while i < chars.len() && is_token_char(chars[i]) {
        i += 1;
    }
    i
}

fn is_delimiter(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            ',' | ';'
                | '!'
                | '?'
                | '。'
                | '，'
                | '；'
                | '！'
                | '？'
                | '、'
                | '"'
                | '\''
                | '<'
                | '>'
                | '('
                | ')'
                | '['
                | ']'
                | '{'
                | '}'
                | '（'
                | '）'
                | '【'
                | '】'
        )
}

pub(super) fn value_token_end(chars: &[char], start: usize) -> usize {
    if start >= chars.len() {
        return start;
    }
    let quote = chars[start];
    if quote == '"' || quote == '\'' {
        let mut i = start + 1;
        while i < chars.len() && chars[i] != quote {
            i += 1;
        }
        return if i < chars.len() { i + 1 } else { i };
    }
    let mut i = start;
    while i < chars.len() && !is_delimiter(chars[i]) && !chars[i].is_control() {
        i += 1;
    }
    i
}

pub(super) fn looks_like_secret_token(token: &[char]) -> bool {
    if token.len() >= 20
        && token.iter().any(|c| c.is_ascii_alphabetic())
        && token.iter().any(|c| c.is_ascii_digit())
    {
        return true;
    }
    token.len() >= 32 && token.iter().all(|c| c.is_ascii_hexdigit())
}
