//! `open` link rules (StarDive `open_links.py::link_error`). No DNS or network.

use super::links_ip::{bracketed_netloc_ok, host_ok};
use super::text::{is_printable, is_space, lower, strip};

pub(super) const REFUSED: &str = "open_scheme_refused: use an HTTP or HTTPS link or a mailto draft";
pub(super) const INVALID: &str = "open_invalid_url: check the address and encode spaces as %20";

/// Why `open` refuses `name`, or None for a plain app/folder/link it accepts.
pub(super) fn link_error(name: &str) -> Option<&'static str> {
    let name = strip(name);
    let colon = scheme_end(name)?;
    let scheme = name[..colon].to_ascii_lowercase();
    if !matches!(scheme.as_str(), "http" | "https" | "mailto") {
        return Some(REFUSED);
    }
    if has_bad_char(name) || !is_printable(&unquote(name)) {
        return Some(INVALID);
    }
    if url_ok(name, colon, &scheme) {
        None
    } else {
        Some(INVALID)
    }
}

fn scheme_end(name: &str) -> Option<usize> {
    let b = name.as_bytes();
    if !b.first()?.is_ascii_alphabetic() {
        return None;
    }
    let i = 1 + b[1..]
        .iter()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'.' | b'-'))
        .count();
    (b.get(i) == Some(&b':')).then_some(i)
}

fn has_bad_char(name: &str) -> bool {
    let chars: Vec<char> = name.chars().collect();
    chars.iter().enumerate().any(|(i, &c)| {
        is_space(c)
            || matches!(c, '\\' | '"' | '<' | '>')
            || c == '%'
                && !(chars.get(i + 1).is_some_and(char::is_ascii_hexdigit)
                    && chars.get(i + 2).is_some_and(char::is_ascii_hexdigit))
    })
}

fn unquote(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let mut out = String::new();
    let mut rest = s;
    while !rest.is_empty() {
        let ascii = rest.bytes().take_while(u8::is_ascii).count();
        if ascii == 0 {
            let len = rest.chars().next().map_or(0, char::len_utf8);
            out.push_str(&rest[..len]);
            rest = &rest[len..];
            continue;
        }
        out.push_str(&String::from_utf8_lossy(&unquote_bytes(&rest[..ascii])));
        rest = &rest[ascii..];
    }
    out
}

fn unquote_bytes(run: &str) -> Vec<u8> {
    let mut bits = run.split('%');
    let mut out = bits.next().unwrap_or("").as_bytes().to_vec();
    for item in bits {
        let b = item.as_bytes();
        match (b.first().and_then(hex), b.get(1).and_then(hex)) {
            (Some(hi), Some(lo)) => {
                out.push(hi << 4 | lo);
                out.extend_from_slice(&b[2..]);
            }
            _ => {
                out.push(b'%');
                out.extend_from_slice(b);
            }
        }
    }
    out
}

fn hex(b: &u8) -> Option<u8> {
    (*b as char).to_digit(16).map(|d| d as u8)
}

fn nfkc_has_url_delim(c: char) -> bool {
    matches!(
        c as u32,
        0x2047..=0x2049
            | 0x2100..=0x2101
            | 0x2105..=0x2106
            | 0x2a74
            | 0xfe13
            | 0xfe16
            | 0xfe55..=0xfe56
            | 0xfe5f
            | 0xfe6b
            | 0xff03
            | 0xff0f
            | 0xff1a
            | 0xff1f..=0xff20
    )
}

fn url_ok(name: &str, colon: usize, scheme: &str) -> bool {
    let rest = &name[colon + 1..];
    let (netloc, mut url) = match rest.strip_prefix("//") {
        Some(after) => {
            let end = after.find(['/', '?', '#']).unwrap_or(after.len());
            let netloc = &after[..end];
            let open = netloc.contains('[');
            let close = netloc.contains(']');
            if open != close || open && !bracketed_netloc_ok(netloc) {
                return false;
            }
            (netloc, &after[end..])
        }
        None => ("", rest),
    };
    if let Some(i) = url.find('#') {
        url = &url[..i];
    }
    let mut query = "";
    if let Some(i) = url.find('?') {
        query = &url[i + 1..];
        url = &url[..i];
    }
    if !netloc.is_ascii()
        && netloc
            .chars()
            .filter(|c| !matches!(c, '@' | ':' | '#' | '?'))
            .any(nfkc_has_url_delim)
    {
        return false;
    }
    if scheme == "mailto" {
        if name.get(7..).is_some_and(|r| r.starts_with("//"))
            || name.contains('#')
            || !mailto_path_ok(url)
        {
            return false;
        }
        let bad_field = |f: &str| {
            let key = f.split('=').next().unwrap_or("");
            !matches!(lower(key).as_str(), "subject" | "body") || !f.contains('=')
        };
        return query.is_empty() || !query.split('&').any(bad_field);
    }
    host_ok(netloc)
}

fn mailto_path_ok(path: &str) -> bool {
    let Some((local, domain)) = path.split_once('@') else {
        return false;
    };
    if local.is_empty()
        || local
            .chars()
            .any(|c| matches!(c, '@' | '/' | ':' | ',' | ';' | '?' | '&' | '%'))
    {
        return false;
    }
    !domain.is_empty()
        && domain
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '-'))
}
