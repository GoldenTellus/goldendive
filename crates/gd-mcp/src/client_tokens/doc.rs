//! On-disk tokens.json schema, validation and lookup helpers.
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::apps::validated_apps;
use super::os;
use super::store::{PublicToken, TokenError};

pub const MAX_TOKENS: usize = 256;
pub const MAX_TOKEN_NAME_CHARS: usize = 60;
pub(super) const MAX_APPS_PER_TOKEN: usize = 256;
const MAX_ID_CHARS: usize = 64;
const MAX_CREATED_CHARS: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct TokenRecord {
    pub(super) id: String,
    #[serde(alias = "label")]
    pub(super) name: String,
    pub(super) hash: String,
    #[serde(rename = "allowedApps", alias = "allowed_apps")]
    pub(super) allowed_apps: Vec<String>,
    #[serde(rename = "createdAt", alias = "created_at")]
    pub(super) created_at: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub(super) revoked: bool,
}

impl TokenRecord {
    pub(super) fn public(&self) -> PublicToken {
        PublicToken {
            id: self.id.clone(),
            name: self.name.clone(),
            allowed_apps: self.allowed_apps.clone(),
            created_at: self.created_at.clone(),
        }
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn default_version() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct TokenDoc {
    #[serde(default = "default_version")]
    pub(super) version: u32,
    pub(super) tokens: Vec<TokenRecord>,
}

impl Default for TokenDoc {
    fn default() -> Self {
        Self {
            version: 1,
            tokens: Vec::new(),
        }
    }
}

/// SHA-256 digest as lower-case hex (the only token secret representation stored).
pub fn hash_secret(secret: &str) -> String {
    os::hex_lower(&Sha256::digest(secret.as_bytes()))
}

pub(super) fn validate_name(raw: &str) -> Result<String, TokenError> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(TokenError::InvalidArgs("token name is required".into()));
    }
    if name.chars().any(char::is_control) {
        return Err(TokenError::InvalidArgs(
            "token name must not contain control characters".into(),
        ));
    }
    if name.chars().count() > MAX_TOKEN_NAME_CHARS {
        return Err(TokenError::InvalidArgs(format!(
            "token name must be at most {MAX_TOKEN_NAME_CHARS} characters"
        )));
    }
    Ok(name.to_string())
}

pub(super) fn find_index(tokens: &[TokenRecord], query: &str) -> Result<usize, TokenError> {
    let query = query.trim();
    if query.is_empty() {
        return Err(TokenError::InvalidArgs(
            "token id or name is required".into(),
        ));
    }
    if let Some(index) = tokens.iter().position(|record| record.id == query) {
        return Ok(index);
    }
    let matches: Vec<usize> = tokens
        .iter()
        .enumerate()
        .filter(|(_, record)| record.name == query)
        .map(|(index, _)| index)
        .collect();
    match matches.len() {
        0 => Err(TokenError::NotFound(format!("token \"{query}\" not found"))),
        1 => Ok(matches[0]),
        _ => Err(TokenError::InvalidArgs(format!(
            "multiple tokens named \"{query}\"; specify the token id instead"
        ))),
    }
}

pub(super) fn parse_doc(text: &str, path: &Path) -> Result<TokenDoc, TokenError> {
    let mut doc: TokenDoc = serde_json::from_str(text).map_err(|error| {
        TokenError::Corrupt(format!("{}: invalid tokens file: {error}", path.display()))
    })?;
    if doc.version != 1 {
        return Err(corrupt(
            path,
            &format!("unsupported tokens version {}", doc.version),
        ));
    }
    let mut ids: Vec<String> = Vec::with_capacity(doc.tokens.len());
    for record in &mut doc.tokens {
        if !valid_text(&record.id, MAX_ID_CHARS) {
            return Err(corrupt(path, "invalid token id"));
        }
        if !valid_text(&record.name, MAX_TOKEN_NAME_CHARS) {
            return Err(corrupt(path, "invalid token name"));
        }
        let hash = record.hash.to_ascii_lowercase();
        if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(corrupt(path, "invalid token hash"));
        }
        record.hash = hash;
        if !valid_text(&record.created_at, MAX_CREATED_CHARS) {
            return Err(corrupt(path, "invalid createdAt"));
        }
        record.allowed_apps = validated_apps(&record.allowed_apps, true)
            .map_err(|error| corrupt(path, &error.to_string()))?;
        if ids.iter().any(|id| id == &record.id) {
            return Err(corrupt(path, "duplicate token id"));
        }
        ids.push(record.id.clone());
    }
    doc.tokens.retain(|record| !record.revoked);
    Ok(doc)
}

fn valid_text(value: &str, max_chars: usize) -> bool {
    let value = value.trim();
    !value.is_empty() && value.chars().count() <= max_chars && !value.chars().any(char::is_control)
}

fn corrupt(path: &Path, reason: &str) -> TokenError {
    TokenError::Corrupt(format!("{}: {reason}", path.display()))
}
