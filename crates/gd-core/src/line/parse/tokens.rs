//! Number and token helpers matching StarDive's Python regexes.

use super::digits::digit_value;
use super::text::round;

/// `_NUM` prefix: optional `-`, then one or more digits (any script).
pub(super) fn num_prefix(s: &str) -> Option<(&str, &str)> {
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut i = 0;
    if chars.first().map(|p| p.1) == Some('-') {
        i = 1;
    }
    let d0 = i;
    while i < chars.len() && digit_value(chars[i].1).is_some() {
        i += 1;
    }
    if i == d0 {
        return None;
    }
    if i < chars.len() && chars[i].1 == '.' {
        let after = i + 1;
        let mut j = after;
        while j < chars.len() && digit_value(chars[j].1).is_some() {
            j += 1;
        }
        if j > after {
            i = j;
        }
    }
    let end = chars.get(i).map_or(s.len(), |p| p.0);
    Some((&s[..end], &s[end..]))
}

pub(super) fn starts_number(s: &str) -> bool {
    num_prefix(s).is_some()
}

/// Fullmatch `-?\d+(?:\.\d+)?`, int32 range, Python `round`.
pub(super) fn number(t: &str) -> Option<i64> {
    let (head, rest) = num_prefix(t)?;
    if !rest.is_empty() {
        return None;
    }
    let mut ascii = String::with_capacity(head.len());
    for c in head.chars() {
        if c == '-' || c == '.' {
            ascii.push(c);
        } else {
            ascii.push(char::from_digit(digit_value(c)?, 10)?);
        }
    }
    let v = ascii.parse::<f64>().ok()?;
    if !(-(2f64.powi(31))..=(2f64.powi(31) - 1.0)).contains(&v) {
        return None;
    }
    Some(round(v))
}

pub(super) fn nums(tokens: &[&str], n: usize) -> Option<Vec<i64>> {
    if tokens.len() < n {
        return None;
    }
    tokens[..n].iter().map(|t| number(t)).collect()
}

/// `#(\d{1,6})\b(.*)$` (with re.S) used for element lines.
pub(super) fn elem_boundary(rest: &str) -> Option<(i64, &str)> {
    let chars: Vec<(usize, char)> = rest.char_indices().collect();
    if chars.first().map(|p| p.1) != Some('#') {
        return None;
    }
    let mut i = 1;
    let mut value = 0i64;
    while i < chars.len() {
        let Some(d) = digit_value(chars[i].1) else {
            break;
        };
        if i > 6 {
            return None;
        }
        value = value * 10 + i64::from(d);
        i += 1;
    }
    if i == 1 || i > 7 {
        return None;
    }
    let end = chars.get(i).map_or(rest.len(), |p| p.0);
    let tail = &rest[end..];
    if let Some(c) = tail.chars().next() {
        if c.is_alphanumeric() || c == '_' {
            return None;
        }
    }
    Some((value, tail))
}

/// Fullmatch `#(\d{1,6})` used by draw lines.
pub(super) fn elem_full(token: &str) -> Option<i64> {
    let mut chars = token.chars();
    if chars.next() != Some('#') {
        return None;
    }
    let mut count = 0;
    let mut value = 0i64;
    for c in chars {
        let d = digit_value(c)?;
        count += 1;
        if count > 6 {
            return None;
        }
        value = value * 10 + i64::from(d);
    }
    (count > 0).then_some(value)
}

/// `re.split(r"[\s,]+", rest)` without empties.
pub(super) fn split_sep(rest: &str) -> Vec<&str> {
    rest.split(|c: char| super::text::is_space(c) || c == ',')
        .filter(|t| !t.is_empty())
        .collect()
}
