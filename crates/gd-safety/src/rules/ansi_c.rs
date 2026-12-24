//! Bash ANSI-C quoting (`$'...'`) readings used by the POSIX deny rules.

fn decode_escape(chars: &[char], i: usize) -> (i32, usize) {
    // i points at the backslash; returns (value, next index).
    if i + 1 >= chars.len() {
        return ('\\' as i32, i + 1);
    }
    let c = chars[i + 1];
    match c {
        'a' => (7, i + 2),
        'b' => (8, i + 2),
        'e' | 'E' => (27, i + 2),
        'f' => (12, i + 2),
        'n' => (10, i + 2),
        'r' => (13, i + 2),
        't' => (9, i + 2),
        'v' => (11, i + 2),
        '\\' | '\'' | '"' | '?' => (c as i32, i + 2),
        'x' => {
            let mut j = i + 2;
            let mut val = 0i32;
            let mut digits = 0;
            while j < chars.len() && digits < 2 && chars[j].is_ascii_hexdigit() {
                val = val * 16 + chars[j].to_digit(16).unwrap_or(0) as i32;
                j += 1;
                digits += 1;
            }
            if digits == 0 {
                ('x' as i32, i + 2)
            } else {
                (val, j)
            }
        }
        'u' | 'U' => {
            let max = if c == 'u' { 4 } else { 8 };
            let mut j = i + 2;
            let mut val = 0i32;
            let mut digits = 0;
            while j < chars.len() && digits < max && chars[j].is_ascii_hexdigit() {
                val = val * 16 + chars[j].to_digit(16).unwrap_or(0) as i32;
                j += 1;
                digits += 1;
            }
            if digits == 0 {
                (c as i32, i + 2)
            } else {
                (val, j)
            }
        }
        '0'..='7' => {
            let mut j = i + 1;
            let mut val = 0i32;
            let mut digits = 0;
            while j < chars.len() && digits < 3 && matches!(chars[j], '0'..='7') {
                val = val * 8 + (chars[j] as u32 - '0' as u32) as i32;
                j += 1;
                digits += 1;
            }
            (val, j)
        }
        _ => (c as i32, i + 2),
    }
}

fn decode_body(body: &str, cut: bool) -> String {
    let chars: Vec<char> = body.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' {
            let (val, next) = decode_escape(&chars, i);
            if val == 0 {
                if cut {
                    break;
                }
                i = next;
                continue;
            }
            if let Some(ch) = char::from_u32(val as u32) {
                out.push(ch);
            }
            i = next;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Replace every `$'...'` with bash's decoded reading (NUL handling per `cut`).
pub fn decode_ansi_c(text: &str, cut: bool) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' && i + 1 < chars.len() {
            if chars[i + 1] == '"' {
                i += 1;
                continue;
            }
            if chars[i + 1] == '\'' {
                let mut j = i + 2;
                while j < chars.len() {
                    if chars[j] == '\\' && j + 1 < chars.len() {
                        j += 2;
                        continue;
                    }
                    if chars[j] == '\'' {
                        break;
                    }
                    j += 1;
                }
                if j < chars.len() {
                    let body: String = chars[i + 2..j].iter().collect();
                    out.push_str(&decode_body(&body, cut));
                    i = j + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Whether a `$'...'` escape decodes to an ASCII letter or digit (asks).
pub fn ansi_c_spells_command(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i + 1 < chars.len() {
        if chars[i] == '$' && chars[i + 1] == '\'' {
            let mut j = i + 2;
            while j < chars.len() && chars[j] != '\'' {
                if chars[j] != '\\' {
                    j += 1;
                    continue;
                }
                if j + 1 < chars.len() && matches!(chars[j + 1], 'x' | 'u' | 'U' | '0'..='7') {
                    let (val, next) = decode_escape(&chars, j);
                    if (0..0x80).contains(&val)
                        && char::from_u32(val as u32).is_some_and(|c| c.is_ascii_alphanumeric())
                    {
                        return true;
                    }
                    j = next;
                } else {
                    j += 2;
                }
            }
            i = j;
        } else {
            i += 1;
        }
    }
    false
}
