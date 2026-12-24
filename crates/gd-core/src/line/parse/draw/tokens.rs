use super::super::text::is_space;

/// Split on spaces and commas outside quotes; an unclosed quote is an error.
pub(super) fn tokens(rest: &str) -> Result<Vec<String>, &'static str> {
    let chars: Vec<char> = rest.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    loop {
        while i < chars.len() && (is_space(chars[i]) || chars[i] == ',') {
            i += 1;
        }
        if i >= chars.len() {
            return Ok(out);
        }
        let start = i;
        if chars[i] == '"' || chars[i] == '\'' {
            let q = chars[i];
            i += 1;
            loop {
                match chars.get(i) {
                    None => return Err("unterminated quoted string"),
                    Some(&c) if c == q => {
                        i += 1;
                        break;
                    }
                    Some('\\') => match chars.get(i + 1) {
                        Some(&n) if n != '\n' => i += 2,
                        _ => return Err("unterminated quoted string"),
                    },
                    Some(_) => i += 1,
                }
            }
        } else {
            while i < chars.len() && !(is_space(chars[i]) || matches!(chars[i], ',' | '"' | '\'')) {
                i += 1;
            }
        }
        out.push(chars[start..i].iter().collect());
    }
}
