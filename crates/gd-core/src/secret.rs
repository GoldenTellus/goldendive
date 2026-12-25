//! SecretRef resolution and redaction for `secret.fill`.
//!
//! Values are read on demand from an environment adapter or a Keychain abstraction and are never
//! carried in [`Step::args`](crate::ir::Step), events, receipts or errors. `SecretValue` redacts its
//! `Debug`/`Display` output; callers must opt in through [`SecretValue::expose`] only when handing
//! the value to an executor.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use serde_json::Value;

use crate::executor::{CoreError, CoreResult};

pub const SECRET_REDACTED: &str = "[redacted]";
pub const DEFAULT_ENV_PREFIX: &str = "GOLDENDIVE_SECRET_";

/// A sensitive value that never renders itself in logs or errors.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretValue(String);

impl SecretValue {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// Explicitly expose the raw value for executor delivery only.
    pub fn expose(&self) -> &str {
        &self.0
    }
    pub fn redact_text(&self, text: &str) -> String {
        if self.0.is_empty() {
            text.to_string()
        } else {
            text.replace(&self.0, SECRET_REDACTED)
        }
    }
    pub fn redact_json(&self, value: &Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.redact_text(text)),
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

impl fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretValue([redacted])")
    }
}

impl fmt::Display for SecretValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(SECRET_REDACTED)
    }
}

/// Environment/Keychain abstraction used by the engine for `Target::Secret` and `secret.fill`.
pub trait SecretSource: Send + Sync {
    fn resolve(&self, site: &str, account: Option<&str>) -> CoreResult<SecretValue>;
}

fn missing(site: &str) -> CoreError {
    CoreError::new(
        "secret_unavailable",
        format!("no saved secret is configured for {site}"),
    )
}

fn sanitize(part: &str) -> String {
    part.trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

/// Derive the environment variable name for a site/account pair.
pub fn env_var_name(prefix: &str, site: &str, account: Option<&str>) -> Option<String> {
    let site = site.trim();
    if site.is_empty() {
        return None;
    }
    if let Some(exact) = site.strip_prefix("env:") {
        let exact = exact.trim();
        return (!exact.is_empty()).then(|| exact.to_string());
    }
    let mut name = format!("{prefix}{}", sanitize(site));
    if let Some(account) = account.map(str::trim).filter(|a| !a.is_empty()) {
        name.push('_');
        name.push_str(&sanitize(account));
    }
    Some(name)
}

/// Reads from process environment by default, or an injected map in tests.
#[derive(Debug, Clone)]
pub struct EnvSecretSource {
    prefix: String,
    values: Option<HashMap<String, String>>,
}

impl Default for EnvSecretSource {
    fn default() -> Self {
        Self::new()
    }
}

impl EnvSecretSource {
    pub fn new() -> Self {
        Self {
            prefix: DEFAULT_ENV_PREFIX.to_string(),
            values: None,
        }
    }
    pub fn with_prefix(prefix: impl Into<String>) -> Self {
        Self {
            prefix: prefix.into(),
            values: None,
        }
    }
    pub fn from_map(values: HashMap<String, String>) -> Self {
        Self {
            prefix: DEFAULT_ENV_PREFIX.to_string(),
            values: Some(values),
        }
    }
    fn get(&self, name: &str) -> Option<String> {
        match &self.values {
            Some(map) => map.get(name).cloned(),
            None => std::env::var(name).ok(),
        }
    }
}

impl SecretSource for EnvSecretSource {
    fn resolve(&self, site: &str, account: Option<&str>) -> CoreResult<SecretValue> {
        let name = env_var_name(&self.prefix, site, account).ok_or_else(|| missing(site))?;
        self.get(&name)
            .filter(|value| !value.is_empty())
            .map(SecretValue::new)
            .ok_or_else(|| missing(site))
    }
}

/// A keychain-like backend; real macOS/Windows Keychain code lives in platform adapters.
pub trait KeychainBackend: Send + Sync {
    fn find_password(&self, site: &str, account: Option<&str>) -> Option<String>;
}

/// Reads one saved item from a Keychain backend; never logs or persists the value.
pub struct KeychainSecretSource<'a> {
    backend: &'a dyn KeychainBackend,
}

impl<'a> KeychainSecretSource<'a> {
    pub fn new(backend: &'a dyn KeychainBackend) -> Self {
        Self { backend }
    }
}

impl SecretSource for KeychainSecretSource<'_> {
    fn resolve(&self, site: &str, account: Option<&str>) -> CoreResult<SecretValue> {
        let site = site.trim();
        if site.is_empty() {
            return Err(missing(site));
        }
        self.backend
            .find_password(site, account)
            .filter(|value| !value.is_empty())
            .map(SecretValue::new)
            .ok_or_else(|| missing(site))
    }
}

/// Convenience chain: env first, then Keychain.
pub struct ChainSecretSource<'a> {
    sources: Vec<&'a dyn SecretSource>,
}

impl<'a> ChainSecretSource<'a> {
    pub fn new(sources: impl IntoIterator<Item = &'a dyn SecretSource>) -> Self {
        Self {
            sources: sources.into_iter().collect(),
        }
    }
}

impl SecretSource for ChainSecretSource<'_> {
    fn resolve(&self, site: &str, account: Option<&str>) -> CoreResult<SecretValue> {
        let mut last = missing(site);
        for source in &self.sources {
            match source.resolve(site, account) {
                Ok(value) => return Ok(value),
                Err(err) => last = err,
            }
        }
        Err(last)
    }
}

/// In-memory map adapter for tests (`site` or `site/account` keys).
#[derive(Debug, Clone, Default)]
pub struct MapSecretSource {
    values: Arc<HashMap<String, String>>,
}

impl MapSecretSource {
    pub fn new(values: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>) -> Self {
        Self {
            values: Arc::new(
                values
                    .into_iter()
                    .map(|(k, v)| (k.into(), v.into()))
                    .collect(),
            ),
        }
    }
    fn key(site: &str, account: Option<&str>) -> String {
        match account.map(str::trim).filter(|a| !a.is_empty()) {
            Some(account) => format!("{site}/{account}"),
            None => site.to_string(),
        }
    }
}

impl SecretSource for MapSecretSource {
    fn resolve(&self, site: &str, account: Option<&str>) -> CoreResult<SecretValue> {
        let key = Self::key(site.trim(), account);
        self.values
            .get(&key)
            .filter(|value| !value.is_empty())
            .map(SecretValue::new)
            .ok_or_else(|| missing(site))
    }
}

/// Redact known secret values from arbitrary text (used for executor evidence/hints).
pub fn redact_secrets(text: &str, secrets: &[&SecretValue]) -> String {
    let mut out = text.to_string();
    for secret in secrets {
        out = secret.redact_text(&out);
    }
    out
}

#[cfg(test)]
mod tests;
