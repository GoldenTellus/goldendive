//! Bounded secret redaction for fastbrain memory text fields.
//!
//! Redacted before storage: task titles, task meta values, VFS file content,
//! history summaries and receipts, and checkpoint primary goals. Identifiers
//! (`task_id`, file path, blob id, `scope_key`, role) are stored verbatim;
//! callers must not put secrets in them. Plain blob bytes (frames/audio) are
//! media payloads and are not text-redacted.
//!
//! Patterns removed: `sk-*` / `sk_*` / GitHub / AWS / Slack / JWT-like token
//! prefixes, `Bearer <value>`, credential keywords followed by `=`, `:`, `：`,
//! `is`, `是`, `为`, `填` or a space and a value (password/passwd/passcode/pwd/
//! pin/otp/api key/secret key/access token/authorization/verification code/
//! 密码/口令/验证码/私钥/助记词/银行卡号/信用卡号/身份证号 etc.), and long
//! mixed alphanumeric tokens (>=20 chars with letters and digits, or >=32 hex).

use serde_json::Value;

use super::redact_match::{try_bearer, try_keyword};
use super::redact_scan::{
    is_ascii_word_char, is_token_char, looks_like_secret_token, starts_secret_prefix, token_end,
};

/// Replacement marker used by all redaction rules.
pub const REDACTION_MARK: &str = "[REDACTED]";

const DEFAULT_MAX_INPUT_CHARS: usize = 65_536;
const BUILTIN_KEYWORDS: &[&str] = &[
    "verification code",
    "auth code",
    "private key",
    "private_key",
    "secret key",
    "secret_key",
    "api key",
    "api_key",
    "apikey",
    "access token",
    "access_token",
    "auth token",
    "auth_token",
    "authorization",
    "credential",
    "credentials",
    "password",
    "passwd",
    "passcode",
    "passphrase",
    "pwd",
    "pin",
    "otp",
    "cvv",
    "cvc",
    "银行卡号",
    "信用卡号",
    "身份证号",
    "助记词",
    "安全码",
    "验证码",
    "动态码",
    "校验码",
    "登录码",
    "取件码",
    "私钥",
    "密码",
    "口令",
];

/// Configurable bounded redactor. Clone it or provide extra keyword patterns.
#[derive(Debug, Clone)]
pub struct MemoryRedactor {
    pub max_input_chars: usize,
    keywords: Vec<Vec<char>>,
}

impl Default for MemoryRedactor {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_INPUT_CHARS)
    }
}

impl MemoryRedactor {
    /// Build a redactor with the builtin keyword set and an input char bound.
    pub fn new(max_input_chars: usize) -> Self {
        let builtin: Vec<String> = BUILTIN_KEYWORDS.iter().map(|s| (*s).to_string()).collect();
        Self {
            max_input_chars: max_input_chars.max(1),
            keywords: Vec::new(),
        }
        .with_extra_keywords(builtin)
    }

    /// Add lowercased credential keywords (multi-word phrases allowed).
    pub fn with_extra_keywords<I, S>(mut self, words: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        for word in words {
            let normalized = word.as_ref().trim().to_lowercase();
            if !normalized.is_empty() {
                let chars: Vec<char> = normalized.chars().collect();
                if !self.keywords.contains(&chars) {
                    self.keywords.push(chars);
                }
            }
        }
        self.keywords.sort_by_key(|kw| std::cmp::Reverse(kw.len()));
        self
    }

    /// Redact secrets from text, truncating the input to `max_input_chars`.
    pub fn redact(&self, text: &str) -> String {
        if text.is_empty() {
            return String::new();
        }
        let chars: Vec<char> = text.chars().take(self.max_input_chars).collect();
        let mut out = String::new();
        let mut i = 0;
        while i < chars.len() {
            let boundary = i == 0 || !is_ascii_word_char(chars[i - 1]);
            if boundary {
                if let Some(end) = try_bearer(&chars, i, &mut out) {
                    i = end;
                    continue;
                }
            }
            if boundary && starts_secret_prefix(&chars, i) {
                let end = token_end(&chars, i);
                out.push_str(REDACTION_MARK);
                i = end;
                continue;
            }
            if let Some(end) = try_keyword(&self.keywords, &chars, i, boundary, &mut out) {
                i = end;
                continue;
            }
            if boundary && is_token_char(chars[i]) {
                let end = token_end(&chars, i);
                if looks_like_secret_token(&chars[i..end]) {
                    out.push_str(REDACTION_MARK);
                } else {
                    out.extend(chars[i..end].iter());
                }
                i = end;
                continue;
            }
            out.push(chars[i]);
            i += 1;
        }
        out
    }

    /// Recursively redact string values inside JSON metadata (keys are kept).
    pub fn redact_json(&self, value: &Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.redact(text)),
            Value::Array(items) => {
                Value::Array(items.iter().map(|v| self.redact_json(v)).collect())
            }
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(k, v)| (k.clone(), self.redact_json(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
}
