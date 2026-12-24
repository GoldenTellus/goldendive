//! `type` command payload extraction (mirrors upstream `_unquote`).

/// Extract and unescape the text payload of a `type "..."` / `type #N "..."`
/// line. Returns None for other lines or malformed/unterminated quotes.
pub fn extract_type_text(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    if !trimmed.to_ascii_lowercase().starts_with("type ") {
        return None;
    }
    let rest = &trimmed[5..];
    let start = rest.find(['"', '\''])?;
    let quote = rest[start..].chars().next()?;
    let body = &rest[start + 1..];
    let mut out = String::new();
    let mut chars = body.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(nxt) = chars.next() {
                match nxt {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    '"' => out.push('"'),
                    '\'' => out.push('\''),
                    '\\' => out.push('\\'),
                    other => {
                        out.push('\\');
                        out.push(other);
                    }
                }
                continue;
            }
            out.push('\\');
            continue;
        }
        if ch == quote {
            return Some(out);
        }
        out.push(ch);
    }
    None
}

/// The raw line plus, for a `type` line, its decoded payload.
pub fn command_texts(line: &str) -> Vec<String> {
    let mut texts = vec![line.to_string()];
    if let Some(text) = extract_type_text(line) {
        if text != line {
            texts.push(text);
        }
    }
    texts
}
