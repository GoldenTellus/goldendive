//! Refuse drawn text that asks the user for a password or one-time code.

fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn boundary(chars: &[char], i: usize) -> bool {
    let prev = i > 0 && word_char(chars[i - 1]);
    let next = i < chars.len() && word_char(chars[i]);
    prev != next
}

fn lower_char(c: char) -> char {
    c.to_ascii_lowercase()
}

fn matches_at(chars: &[char], i: usize, pat: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    i + p.len() <= chars.len()
        && p.iter()
            .enumerate()
            .all(|(k, &pc)| lower_char(chars[i + k]) == lower_char(pc))
}

fn end_ok(chars: &[char], mut end: usize) -> bool {
    if chars.get(end) == Some(&'s') {
        end += 1;
    }
    boundary(chars, end)
}

fn simple_secret(chars: &[char], j: usize) -> bool {
    for base in ["password", "passcode", "passphrase", "pin"] {
        if matches_at(chars, j, base) && end_ok(chars, j + base.len()) {
            return true;
        }
    }
    false
}

fn code_secret(chars: &[char], j: usize) -> bool {
    for prefix in [
        "verification",
        "security",
        "one-time",
        "one time",
        "2fa",
        "login",
        "sms",
        "authentication",
    ] {
        if matches_at(chars, j, prefix) {
            let after = j + prefix.chars().count();
            if matches_at(chars, after, " code") && end_ok(chars, after + 5) {
                return true;
            }
        }
    }
    false
}

fn secret_at(chars: &[char], j: usize) -> bool {
    simple_secret(chars, j) || code_secret(chars, j)
}

const VERBS: &[&str] = &[
    "enter", "type", "give", "send", "share", "tell", "provide", "paste", "input", "write",
    "re-enter", "reenter", "confirm", "submit", "say", "read out", "what's", "what is",
];

/// True when `text` asks the user for a credential.
pub(crate) fn asks_for_secret(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    for i in 0..chars.len() {
        if !boundary(&chars, i) {
            continue;
        }
        for verb in VERBS {
            if !matches_at(&chars, i, verb) {
                continue;
            }
            let after = i + verb.chars().count();
            if !boundary(&chars, after) {
                continue;
            }
            for k in 0..=30usize {
                let j = after + k;
                if j > chars.len() {
                    break;
                }
                if k > 0 && matches!(chars[j - 1], '.' | '\n') {
                    break;
                }
                if boundary(&chars, j) && secret_at(&chars, j) {
                    return true;
                }
            }
        }
    }
    false
}
