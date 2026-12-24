//! Windows PowerShell encoded commands, `= iex`, and Defender-off checks.

use super::text::is_word_char;

pub(super) fn defender_off(low: &str) -> bool {
    let mut from = 0;
    while let Some(pos) = low[from..].find("-mppreference") {
        let start = from + pos;
        from = start + "-mppreference".len();
        let before = &low[..start];
        let cmd_ok = before.ends_with("set") || before.ends_with("add");
        if !cmd_ok {
            continue;
        }
        let rest = &low[start + "-mppreference".len()..];
        let rest = rest.split([';', '&', '|', '\n', '\r']).next().unwrap_or("");
        let mut i = 0;
        while i < rest.len() {
            let Some(rel) = rest[i..].find('-') else {
                break;
            };
            let dash = i + rel;
            let mut j = dash + 1;
            while j < rest.len() && rest.as_bytes()[j].is_ascii_alphabetic() {
                j += 1;
            }
            let switch = &rest[dash + 1..j];
            if switch.starts_with("exclusion")
                || (switch.starts_with('d') && !switch.starts_with("de"))
            {
                let value_part = rest[j..].trim_start_matches([':', ' ', '\t', '\'', '"']);
                let value: String = value_part
                    .chars()
                    .take_while(|c| !c.is_whitespace() && !matches!(c, ';' | '&' | '|' | ')'))
                    .collect();
                if switch.starts_with("exclusion")
                    || !matches!(value.as_str(), "$false" | "false" | "0")
                {
                    return true;
                }
            }
            i = j.max(dash + 1);
        }
    }
    false
}

pub(super) fn eq_iex(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    let mut from = 0;
    while let Some(rel) = low[from..].find('=') {
        let mut i = from + rel + 1;
        while i < low.len() && low.as_bytes()[i].is_ascii_whitespace() {
            i += 1;
        }
        let rest = &low[i..];
        if let Some(after) = rest.strip_prefix("iex") {
            if !after.chars().next().is_some_and(is_word_char) {
                return true;
            }
        }
        if let Some(after) = rest.strip_prefix("invoke-expression") {
            if !after.chars().next().is_some_and(is_word_char) {
                return true;
            }
        }
        from = from + rel + 1;
        if from >= low.len() {
            break;
        }
    }
    false
}

pub(super) fn ps_encoded_deny(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    let chars: Vec<char> = low.chars().collect();
    let mut from = 0;
    while let Some(rel) = low[from..]
        .find("powershell")
        .or_else(|| low[from..].find("pwsh"))
    {
        let start = from + rel;
        let word_len = if low[start..].starts_with("powershell") {
            10
        } else {
            4
        };
        from = start + word_len;
        let mut idx = start + word_len;
        while idx < chars.len() {
            let ch = chars[idx];
            if matches!(ch, '-' | '/' | '–' | '—' | '―') {
                let mut j = idx + 1;
                if chars.get(j).is_some_and(|c| *c == '\'' || *c == '"') {
                    j += 1;
                }
                let name_start = j;
                while j < chars.len() && chars[j].is_ascii_alphabetic() {
                    j += 1;
                }
                let name: String = chars[name_start..j].iter().collect();
                let next = chars.get(j).copied();
                let at_token_end = next.is_none()
                    || next
                        .is_some_and(|c| c.is_whitespace() || matches!(c, '\'' | '"' | ',' | ':'));
                if encoded_prefix(&name) && at_token_end {
                    return true;
                }
                idx = j.max(idx + 1);
                continue;
            }
            idx += 1;
        }
    }
    false
}

fn encoded_prefix(name: &str) -> bool {
    let candidates = [
        "encodedcommand",
        "encodedcomman",
        "encodedcomma",
        "encodedcomm",
        "encodedcom",
        "encodedco",
        "encodedc",
        "encoded",
        "encode",
        "encod",
        "enco",
        "enc",
        "en",
        "ec",
        "e",
    ];
    let Some(len) = candidates
        .iter()
        .find(|candidate| name.starts_with(**candidate))
        .map(|candidate| candidate.len())
    else {
        return false;
    };
    name.len() == len || name.chars().nth(len) == Some(':')
}
