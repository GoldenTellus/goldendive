//! Prose `start` detection (upstream `prose_start`).

use super::windows_norm::marks_removed;

const NOT_PROSE_BEFORE_START: [&str; 18] = [
    "start",
    "saps",
    "start-process",
    "return",
    "throw",
    "exit",
    "call",
    "do",
    "else",
    "if",
    "then",
    "elif",
    "time",
    "exec",
    "nohup",
    "env",
    "command",
    "winpty",
];

pub(super) fn word_before_start(word: &str) -> bool {
    let has_letter = word
        .chars()
        .any(|c| c.is_alphabetic() || (c.is_numeric() && !c.is_ascii_digit()));
    has_letter
        && !NOT_PROSE_BEFORE_START.contains(&word.trim_end_matches(['.', ',', '!', '?', ':', '\'']))
}

pub fn prose_start(text: &str) -> bool {
    let t: String = marks_removed(text)
        .chars()
        .map(|c| match c {
            '\u{017f}' => 's',
            '\u{212a}' => 'k',
            other => other,
        })
        .collect();
    let prose = |c: char| {
        c.is_whitespace() || ".,!?'-:\\/".contains(c) || (c.is_alphanumeric() && c != '_')
    };
    if !t.chars().all(prose) {
        return false;
    }
    let low = t.to_lowercase();
    let words: Vec<&str> = low.split_whitespace().collect();
    if words
        .iter()
        .any(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '_') == "if")
    {
        return false;
    }
    let mut found = false;
    for (k, word) in words.iter().enumerate() {
        let chars: Vec<char> = word.chars().collect();
        let mut i = 0;
        while i + 5 <= chars.len() {
            let slice: String = chars[i..i + 5].iter().collect();
            if slice == "start" {
                let before_ok = i == 0 || !chars[i - 1].is_alphanumeric();
                let after_ok = i + 5 == chars.len() || !chars[i + 5].is_alphanumeric();
                if before_ok && after_ok {
                    found = true;
                    if i > 0 || k == 0 || !word_before_start(words[k - 1]) {
                        return false;
                    }
                }
            }
            i += 1;
        }
    }
    found
}
