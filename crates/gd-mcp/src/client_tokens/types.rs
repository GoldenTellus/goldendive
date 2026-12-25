//! Public token/trust value types shared by stores, auth and CLI.
use std::fmt;

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenError {
    InvalidArgs(String),
    HighRisk(String),
    NotFound(String),
    Limit(String),
    Store(String),
    Corrupt(String),
    RandomUnavailable(String),
}

impl fmt::Display for TokenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidArgs(message)
            | Self::HighRisk(message)
            | Self::NotFound(message)
            | Self::Limit(message)
            | Self::Store(message)
            | Self::Corrupt(message)
            | Self::RandomUnavailable(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for TokenError {}

/// Secret-free public view of one active token (list/CLI output).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicToken {
    pub id: String,
    pub name: String,
    #[serde(rename = "allowedApps")]
    pub allowed_apps: Vec<String>,
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

/// Result of creating a token: the plaintext secret is returned exactly once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedToken {
    pub token: String,
    pub record: PublicToken,
}

/// Result of revoking a token id/name (idempotent when already absent).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevokedToken {
    pub revoked: bool,
    pub id: String,
    pub name: Option<String>,
}

/// Authenticated per-client grant resolved from a bearer secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientGrant {
    pub id: String,
    pub name: String,
    pub allowed_apps: Vec<String>,
}

impl ClientGrant {
    /// Empty allowlists deny every app; matching is case-insensitive.
    pub fn allows_app(&self, app: &str) -> bool {
        let key = app.trim();
        !key.is_empty()
            && self
                .allowed_apps
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(key))
    }
}
