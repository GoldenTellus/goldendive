//! Reader folding used by the risky-name floor and fast-path field checks.

pub fn reader_norm(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if is_invisible(ch) {
            continue;
        }
        if let Some(extra) = fold_compatibility(ch) {
            out.push_str(extra);
            continue;
        }
        if let Some(ascii) = fold_math_alphanumeric(ch) {
            out.push(ascii.to_ascii_lowercase());
            continue;
        }
        let ch = fold_fullwidth(ch);
        out.extend(ch.to_lowercase());
    }
    out
}

/// NFKC-ish case folding for letters the Unicode compatibility tables change:
/// German sharp s (`Paßwort` -> `password`) and common ligatures.
fn fold_compatibility(c: char) -> Option<&'static str> {
    match c {
        'ß' | 'ẞ' => Some("ss"),
        'ﬀ' => Some("ff"),
        'ﬁ' => Some("fi"),
        'ﬂ' => Some("fl"),
        'ﬃ' => Some("ffi"),
        'ﬄ' => Some("ffl"),
        'ﬅ' | 'ﬆ' => Some("st"),
        _ => None,
    }
}

/// Mathematical Alphanumeric Symbols (U+1D400..U+1D7FF) and enclosed
/// alphanumerics (circled letters/digits) folded to ASCII.
fn fold_math_alphanumeric(c: char) -> Option<char> {
    let cp = c as u32;
    if (0x24B6..=0x24CF).contains(&cp) {
        return char::from_u32('A' as u32 + (cp - 0x24B6));
    }
    if (0x24D0..=0x24E9).contains(&cp) {
        return char::from_u32('a' as u32 + (cp - 0x24D0));
    }
    if (0x2460..=0x2468).contains(&cp) {
        return char::from_u32('1' as u32 + (cp - 0x2460));
    }
    if cp == 0x24EA {
        return Some('0');
    }
    for start in [0x1D7CE, 0x1D7D8, 0x1D7E2, 0x1D7EC, 0x1D7F6] {
        if (start..start + 10).contains(&cp) {
            return char::from_u32('0' as u32 + (cp - start));
        }
    }
    for start in [
        0x1D400, 0x1D434, 0x1D468, 0x1D49C, 0x1D4D0, 0x1D504, 0x1D538, 0x1D56C, 0x1D5A0, 0x1D5D4,
        0x1D608, 0x1D63C, 0x1D670,
    ] {
        if (start..start + 26).contains(&cp) {
            return char::from_u32('A' as u32 + (cp - start));
        }
    }
    for start in [
        0x1D41A, 0x1D44E, 0x1D482, 0x1D4B6, 0x1D4EA, 0x1D51E, 0x1D552, 0x1D586, 0x1D5BA, 0x1D5EE,
        0x1D622, 0x1D656, 0x1D68A,
    ] {
        if (start..start + 26).contains(&cp) {
            return char::from_u32('a' as u32 + (cp - start));
        }
    }
    None
}

pub fn fold_fullwidth(c: char) -> char {
    if ('\u{ff01}'..='\u{ff5e}').contains(&c) {
        char::from_u32(c as u32 - 0xff01 + 0x21).unwrap_or(c)
    } else {
        c
    }
}

pub fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{00ad}'
            | '\u{034f}'
            | '\u{061c}'
            | '\u{115f}'
            | '\u{1160}'
            | '\u{17b4}'
            | '\u{17b5}'
            | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}'
    )
}

pub fn is_combining_mark(c: char) -> bool {
    matches!(
        c,
        '\u{0300}'..='\u{036f}'
            | '\u{1ab0}'..='\u{1aff}'
            | '\u{1dc0}'..='\u{1dff}'
            | '\u{20d0}'..='\u{20ff}'
            | '\u{fe20}'..='\u{fe2f}'
    )
}

pub fn strip_marks(text: &str) -> String {
    text.chars().filter(|c| !is_combining_mark(*c)).collect()
}

/// Cyrillic and Greek letters drawn like Latin ones (subset of upstream table).
pub fn lookalikes(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'а' => 'a',
            'в' => 'b',
            'е' | 'ё' => 'e',
            'з' => '3',
            'і' | 'ї' => 'i',
            'ј' => 'j',
            'к' => 'k',
            'м' => 'm',
            'н' => 'h',
            'о' => 'o',
            'р' => 'p',
            'с' => 'c',
            'т' => 't',
            'у' => 'y',
            'х' => 'x',
            'ѕ' => 's',
            'ԁ' => 'd',
            'ԛ' => 'q',
            'ԝ' => 'w',
            'һ' => 'h',
            'ӏ' => 'l',
            'α' => 'a',
            'β' => 'b',
            'ε' => 'e',
            'η' => 'n',
            'ι' => 'i',
            'κ' => 'k',
            'ν' => 'v',
            'ο' => 'o',
            'ρ' => 'p',
            'τ' => 't',
            'υ' => 'u',
            'χ' => 'x',
            'ϲ' => 'c',
            'ϳ' => 'j',
            _ => c,
        })
        .collect()
}
