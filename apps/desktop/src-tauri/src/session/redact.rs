//! Secret redaction for session errors, task notes, receipts and history.
//!
//! Known secrets (helper auth token, configured provider key env values) are
//! replaced literally, and common token shapes (`sk-...`, `Bearer ...`) are
//! redacted as a backstop. Typed line text from `type` steps is also treated as
//! sensitive while a task is running so it cannot leak through helper errors.

pub const REDACTED: &str = "[REDACTED]";
const DEFAULT_MAX_CHARS: usize = 512;

#[derive(Debug, Clone, Default)]
pub struct Redactor {
    secrets: Vec<String>,
}

impl Redactor {
    pub fn new(secrets: impl IntoIterator<Item = String>) -> Self {
        let mut values: Vec<String> = secrets
            .into_iter()
            .map(|value| value.trim().to_string())
            .filter(|value| value.len() >= 3)
            .collect();
        values.sort_by_key(|value| std::cmp::Reverse(value.len()));
        values.dedup();
        Self { secrets: values }
    }

    pub fn with_secrets(&self, extra: impl IntoIterator<Item = String>) -> Self {
        let mut all = self.secrets.clone();
        all.extend(extra);
        Self::new(all)
    }

    /// Redact known secrets and common credential shapes from `text`.
    pub fn redact(&self, text: &str) -> String {
        let mut out = text.to_string();
        for secret in &self.secrets {
            if out.contains(secret) {
                out = out.replace(secret, REDACTED);
            }
        }
        redact_patterns(&out)
    }

    /// Redact, strip control characters and bound the output length.
    pub fn sanitize(&self, text: &str) -> String {
        self.sanitize_bounded(text, DEFAULT_MAX_CHARS)
    }

    pub fn sanitize_bounded(&self, text: &str, max_chars: usize) -> String {
        let redacted = self.redact(text);
        redacted
            .chars()
            .filter(|ch| !ch.is_control())
            .take(max_chars)
            .collect()
    }
}

fn is_token_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.')
}

/// Redact `sk-...` style keys and `Bearer <token>` values without regex deps.
fn redact_patterns(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0usize;
    while index < chars.len() {
        let rest: String = chars[index..].iter().take(12).collect();
        if rest.starts_with("Bearer ") || rest.starts_with("bearer ") {
            out.extend(chars[index..index + 7].iter());
            index += 7;
            let start = index;
            while index < chars.len() && !chars[index].is_whitespace() {
                index += 1;
            }
            if index > start {
                out.push_str(REDACTED);
            }
            continue;
        }
        if rest.starts_with("sk-") {
            let start = index + 3;
            let mut end = start;
            while end < chars.len() && is_token_char(chars[end]) {
                end += 1;
            }
            if end.saturating_sub(start) >= 8 {
                out.push_str("sk-");
                out.push_str(REDACTED);
                index = end;
                continue;
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_known_secrets_tokens_and_bearer_values() {
        let redactor = Redactor::new(["tok-super-secret".to_string()]);
        let text = "auth tok-super-secret failed; key sk-abcdefgh12345; Bearer abc.def";
        let out = redactor.redact(text);
        assert!(!out.contains("tok-super-secret"));
        assert!(!out.contains("sk-abcdefgh12345"));
        assert!(!out.contains("abc.def"));
        assert!(out.contains(REDACTED));
    }

    #[test]
    fn short_or_empty_secrets_are_not_catalogued() {
        let redactor = Redactor::new(["".to_string(), "ab".to_string(), "abc".to_string()]);
        assert_eq!(redactor.sanitize("abc xyz"), "[REDACTED] xyz");
    }
}
