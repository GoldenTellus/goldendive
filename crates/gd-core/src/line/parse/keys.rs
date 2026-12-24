//! Key names, aliases, modifiers and combos (StarDive `act/keys.py`).

use super::key_aliases::ALIASES;
use super::text::{lower, strip};

const KEYS: &[&str] = &[
    "a",
    "s",
    "d",
    "f",
    "h",
    "g",
    "z",
    "x",
    "c",
    "v",
    "b",
    "q",
    "w",
    "e",
    "r",
    "y",
    "t",
    "o",
    "u",
    "i",
    "p",
    "l",
    "j",
    "k",
    "n",
    "m",
    "1",
    "2",
    "3",
    "4",
    "6",
    "5",
    "9",
    "7",
    "8",
    "0",
    "=",
    "+",
    "-",
    "]",
    "[",
    "'",
    ";",
    "\\",
    ",",
    "/",
    ".",
    "`",
    "return",
    "tab",
    "space",
    "delete",
    "escape",
    "forwarddelete",
    "home",
    "end",
    "pageup",
    "pagedown",
    "left",
    "right",
    "down",
    "up",
    "help",
    "capslock",
    "f1",
    "f2",
    "f3",
    "f4",
    "f5",
    "f6",
    "f7",
    "f8",
    "f9",
    "f10",
    "f11",
    "f12",
    "volumeup",
    "volumedown",
    "mute",
    "cmd",
    "shift",
    "option",
    "control",
    "fn",
    "rightcmd",
    "rightshift",
    "rightoption",
    "rightcontrol",
];

const MODIFIERS: &[&str] = &[
    "shift",
    "control",
    "option",
    "cmd",
    "fn",
    "rightshift",
    "rightcontrol",
    "rightoption",
    "rightcmd",
];

fn is_key(k: &str) -> bool {
    KEYS.contains(&k)
}

pub(super) fn is_modifier(k: &str) -> bool {
    MODIFIERS.contains(&k)
}

/// Canonical key name, or None. `windows` reads Delete as forward delete.
pub(super) fn normalize_key(name: &str, windows: bool) -> Option<String> {
    let k = lower(strip(name));
    if k.is_empty() {
        return None;
    }
    if k.chars().count() == 1 && is_key(&k) {
        return Some(k);
    }
    if windows && k == "delete" {
        return Some("forwarddelete".into());
    }
    let k = ALIASES
        .iter()
        .find(|(a, _)| *a == k)
        .map_or(k.clone(), |(_, v)| v.to_string());
    is_key(&k).then_some(k)
}

/// "cmd+shift+t" -> ["cmd", "shift", "t"]; None if any key is unknown.
pub(super) fn parse_combo(combo: &str, windows: bool) -> Option<Vec<String>> {
    let text = strip(combo);
    if text == "+" {
        return None;
    }
    let joined = text.replace(' ', "");
    let mut parts: Vec<&str> = joined.split('+').collect();
    if parts.last() == Some(&"") && text.ends_with("++") {
        parts.truncate(parts.len().saturating_sub(2));
        parts.push("+");
    }
    let mut keys = Vec::with_capacity(parts.len());
    for p in parts {
        if p.is_empty() {
            return None;
        }
        keys.push(normalize_key(p, windows)?);
    }
    if keys.is_empty() {
        None
    } else {
        Some(keys)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_aliases_and_combos() {
        assert_eq!(normalize_key(" Ctrl ", false).as_deref(), Some("control"));
        assert_eq!(
            normalize_key("delete", true).as_deref(),
            Some("forwarddelete")
        );
        assert_eq!(normalize_key("delete", false).as_deref(), Some("delete"));
        assert_eq!(normalize_key("\u{212a}", false).as_deref(), Some("k"));
        assert_eq!(
            parse_combo("cmd+shift+t", false).unwrap(),
            ["cmd", "shift", "t"]
        );
        assert_eq!(parse_combo("cmd++", false).unwrap(), ["cmd", "+"]);
        assert!(parse_combo("+", false).is_none());
        assert!(parse_combo("cmd+nope", false).is_none());
    }
}
