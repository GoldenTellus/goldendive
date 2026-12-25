//! Secret wrappers and redaction helpers for provider credentials.
//!
//! Secrets are resolved from environment variables or an injected Keychain-backed
//! [`SecretSource`] and are never logged, persisted, or embedded in error text.

use std::collections::HashMap;
use std::fmt;

pub const REDACTED: &str = "[REDACTED]";

/// A credential value that never renders its contents through `Debug`/`Display`.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretString(String);

impl SecretString {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Explicitly expose the secret for header construction only.
    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.trim().is_empty()
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretString([REDACTED])")
    }
}

/// Abstraction over environment variables and Keychain-backed secret lookups.
///
/// Implementations return the secret for an env/key name without persisting it.
pub trait SecretSource {
    fn get(&self, name: &str) -> Option<String>;
}

/// Process environment adapter; reads only the named variable.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnvSecrets;

impl SecretSource for EnvSecrets {
    fn get(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }
}

impl SecretSource for HashMap<String, String> {
    fn get(&self, name: &str) -> Option<String> {
        HashMap::get(self, name).cloned()
    }
}

/// Replace every occurrence of the supplied secrets in `text`.
pub fn redact_text(text: &str, secrets: &[&str]) -> String {
    let mut out = text.to_string();
    let mut ordered: Vec<&str> = secrets
        .iter()
        .copied()
        .filter(|s| !s.trim().is_empty())
        .collect();
    ordered.sort_by_key(|s| std::cmp::Reverse(s.len()));
    for secret in ordered {
        if out.contains(secret) {
            out = out.replace(secret, REDACTED);
        }
    }
    out
}

fn is_sensitive_header(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "authorization"
            | "proxy-authorization"
            | "x-api-key"
            | "x-goog-api-key"
            | "cookie"
            | "set-cookie"
    )
}

/// Return a copy of headers with sensitive values replaced by `[REDACTED]`.
pub fn redact_headers(headers: &[(&str, &str)]) -> Vec<(String, String)> {
    headers
        .iter()
        .map(|(name, value)| {
            let value = if is_sensitive_header(name) {
                REDACTED.to_string()
            } else {
                value.to_string()
            };
            ((*name).to_string(), value)
        })
        .collect()
}

/// Redact secrets from a response body and cap the preview length.
pub fn redact_body_preview(body: &str, secrets: &[&str], max_len: usize) -> String {
    let mut out = redact_text(body, secrets);
    if out.chars().count() > max_len {
        out = out.chars().take(max_len).collect::<String>();
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_debug_is_redacted() {
        let secret = SecretString::new("sk-live-secret");
        assert_eq!(format!("{secret:?}"), "SecretString([REDACTED])");
        assert_eq!(secret.expose(), "sk-live-secret");
        assert!(!format!("{secret:?}").contains("sk-live-secret"));
    }

    #[test]
    fn redacts_text_headers_and_preview() {
        let text = "auth failed for sk-secret-123 (Bearer sk-secret-123)";
        let redacted = redact_text(text, &["sk-secret-123"]);
        assert!(!redacted.contains("sk-secret-123"));
        assert!(redacted.contains(REDACTED));

        let headers = redact_headers(&[
            ("Authorization", "Bearer sk-secret-123"),
            ("x-api-key", "sk-secret-123"),
            ("content-type", "application/json"),
        ]);
        assert_eq!(headers[0].1, REDACTED);
        assert_eq!(headers[1].1, REDACTED);
        assert_eq!(headers[2].1, "application/json");

        let preview = redact_body_preview("key sk-secret-123 leaked", &["sk-secret-123"], 12);
        assert!(!preview.contains("sk-secret-123"));
        assert!(preview.ends_with('…'));
        assert!(preview.chars().count() <= 13);
    }

    #[test]
    fn map_and_env_sources_lookup_by_name() {
        let mut map = HashMap::new();
        map.insert("OPENAI_API_KEY".to_string(), "v".to_string());
        assert_eq!(map.get("OPENAI_API_KEY").map(String::as_str), Some("v"));
        assert_eq!(map.get("MISSING"), None);
        assert_eq!(
            SecretSource::get(&EnvSecrets, "GOLDENDIVE_TEST_NO_SUCH_ENV"),
            None
        );
    }
}
