//! Security policy for MCP HTTP: bearer auth, session policy, origin checks and limits.
use std::fmt;
use std::time::Duration;

use crate::client_tokens::TokenStore;
use crate::origin::OriginPolicy;
use crate::rate_limit::RateLimitConfig;

pub const MCP_TOKEN_ENV: &str = "GOLDENDIVE_MCP_TOKEN";
pub const MIN_TOKEN_BYTES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionPolicy {
    /// No session ids are issued or validated; GET/DELETE are not offered.
    Stateless,
    /// Initialize issues a session id; supplied ids are validated, omitted ids use POST statelessly.
    Optional,
    /// Non-initialize MCP requests must carry a valid `Mcp-Session-Id`.
    Required,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthPolicyError {
    TooShort,
    NotPrintable,
}

impl fmt::Display for AuthPolicyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort => write!(
                f,
                "MCP bearer token must be at least {MIN_TOKEN_BYTES} bytes"
            ),
            Self::NotPrintable => {
                write!(
                    f,
                    "MCP bearer token must contain only non-space printable ASCII"
                )
            }
        }
    }
}

impl std::error::Error for AuthPolicyError {}

/// Validated MCP bearer token. Debug output never reveals the token bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct BearerToken(Vec<u8>);

impl fmt::Debug for BearerToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BearerToken(<redacted>)")
    }
}

impl BearerToken {
    pub fn new(token: impl AsRef<[u8]>) -> Result<Self, AuthPolicyError> {
        let bytes = token.as_ref();
        if bytes.len() < MIN_TOKEN_BYTES {
            return Err(AuthPolicyError::TooShort);
        }
        if bytes.iter().any(|b| !(0x21..=0x7e).contains(b)) {
            return Err(AuthPolicyError::NotPrintable);
        }
        Ok(Self(bytes.to_vec()))
    }

    /// Constant-time check of an `Authorization: Bearer <token>` header.
    pub fn verify_header(&self, authorization: Option<&str>) -> bool {
        let Some(value) = authorization else {
            return false;
        };
        let Some(presented) = value.strip_prefix("Bearer ") else {
            return false;
        };
        constant_time_eq(presented.as_bytes(), &self.0)
    }
}

/// Constant-time byte comparison for secret tokens.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b) {
        diff |= x ^ y;
    }
    diff == 0
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum AuthPolicy {
    #[default]
    None,
    Bearer(BearerToken),
}

impl AuthPolicy {
    /// Parse `GOLDENDIVE_MCP_TOKEN` semantics: unset means no token; set must be valid.
    pub fn from_env_value(value: Option<&str>) -> Result<Self, AuthPolicyError> {
        match value {
            None => Ok(Self::None),
            Some(token) => Ok(Self::Bearer(BearerToken::new(token)?)),
        }
    }

    pub fn from_env() -> Result<Self, AuthPolicyError> {
        Self::from_env_value(std::env::var(MCP_TOKEN_ENV).ok().as_deref())
    }

    pub fn verify(&self, authorization: Option<&str>) -> bool {
        match self {
            Self::None => true,
            Self::Bearer(token) => token.verify_header(authorization),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HttpPolicy {
    pub auth: AuthPolicy,
    pub session_policy: SessionPolicy,
    pub origin: OriginPolicy,
    pub rate_limit: RateLimitConfig,
    pub keep_alive: bool,
    pub sse_keep_alive: Duration,
    pub max_connections: usize,
    pub max_requests_per_connection: usize,
    /// Require bearer auth on `/health` and `/status` too (off by default for local probes).
    pub protect_health: bool,
    /// Optional per-client token store (`tokens.json`), hot-reloaded per request.
    /// When set, unknown/revoked bearer secrets are rejected with `401 invalid_token`
    /// and per-client tokens are only allowed on `/mcp` (other routes `403`).
    pub client_tokens: Option<TokenStore>,
}

impl Default for HttpPolicy {
    fn default() -> Self {
        Self {
            auth: AuthPolicy::None,
            session_policy: SessionPolicy::Optional,
            origin: OriginPolicy::LoopbackOnly,
            rate_limit: RateLimitConfig::default(),
            keep_alive: true,
            sse_keep_alive: Duration::from_secs(15),
            max_connections: 32,
            max_requests_per_connection: 128,
            protect_health: false,
            client_tokens: None,
        }
    }
}

impl HttpPolicy {
    /// Default policy with bearer auth resolved from `GOLDENDIVE_MCP_TOKEN`
    /// (unset means no token; a set-but-invalid value fails closed).
    pub fn from_env() -> Result<Self, AuthPolicyError> {
        Ok(Self {
            auth: AuthPolicy::from_env()?,
            ..Self::default()
        })
    }

    pub fn with_bearer_token(mut self, token: impl AsRef<[u8]>) -> Result<Self, AuthPolicyError> {
        self.auth = AuthPolicy::Bearer(BearerToken::new(token)?);
        Ok(self)
    }

    pub fn with_auth(mut self, auth: AuthPolicy) -> Self {
        self.auth = auth;
        self
    }

    pub fn with_session_policy(mut self, policy: SessionPolicy) -> Self {
        self.session_policy = policy;
        self
    }

    pub fn with_origin(mut self, origin: OriginPolicy) -> Self {
        self.origin = origin;
        self
    }

    pub fn with_rate_limit(mut self, rate_limit: RateLimitConfig) -> Self {
        self.rate_limit = rate_limit;
        self
    }

    pub fn with_keep_alive(mut self, keep_alive: bool) -> Self {
        self.keep_alive = keep_alive;
        self
    }

    pub fn with_sse_keep_alive(mut self, interval: Duration) -> Self {
        self.sse_keep_alive = interval;
        self
    }

    pub fn with_max_connections(mut self, max: usize) -> Self {
        self.max_connections = max.max(1);
        self
    }

    pub fn with_max_requests_per_connection(mut self, max: usize) -> Self {
        self.max_requests_per_connection = max.max(1);
        self
    }

    /// Enable per-client bearer tokens from a hot-reloading token store.
    pub fn with_client_tokens(mut self, store: TokenStore) -> Self {
        self.client_tokens = Some(store);
        self
    }

    /// Enable per-client bearer tokens from a `tokens.json` path.
    pub fn with_client_tokens_path(mut self, path: impl Into<std::path::PathBuf>) -> Self {
        self.client_tokens = Some(TokenStore::new(path));
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearer_token_rules_and_redaction() {
        assert_eq!(
            BearerToken::new("short").unwrap_err(),
            AuthPolicyError::TooShort
        );
        assert_eq!(
            BearerToken::new("a".repeat(32) + " ").unwrap_err(),
            AuthPolicyError::NotPrintable
        );
        assert_eq!(
            BearerToken::new("a".repeat(31)).unwrap_err(),
            AuthPolicyError::TooShort
        );
        let token = "x".repeat(32);
        let bearer = BearerToken::new(&token).unwrap();
        assert!(bearer.verify_header(Some(&format!("Bearer {token}"))));
        assert!(!bearer.verify_header(Some(&format!("bearer {token}"))));
        assert!(!bearer.verify_header(Some(&format!("Bearer {token}x"))));
        assert!(!bearer.verify_header(None));
        assert!(!format!("{bearer:?}").contains(&token));
    }

    #[test]
    fn env_policy_is_fail_closed_when_set_but_invalid() {
        assert_eq!(AuthPolicy::from_env_value(None).unwrap(), AuthPolicy::None);
        assert!(AuthPolicy::from_env_value(Some("")).is_err());
        assert!(AuthPolicy::from_env_value(Some("too-short")).is_err());
        assert!(AuthPolicy::from_env_value(Some(&"z".repeat(32))).is_ok());
    }
}
