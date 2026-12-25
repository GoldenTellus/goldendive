//! Per-client bearer tokens, app allowlists and the host app trust store
//! (scope A-03/OS-02, CLI A-06).
//!
//! Store files live under `StatePaths.state_dir` (`tokens.json`, `trust.json`),
//! are written atomically with mode 0600 / parent 0700, refuse symlinks and are
//! re-read on every lookup so CLI changes hot-reload immediately. Missing
//! stores are empty; corrupt/unreadable stores fail closed.
mod apps;
mod auth;
mod doc;
pub(crate) mod file;
mod os;
mod store;
mod trust;
mod types;

pub use apps::{
    is_high_risk_app, normalize_apps, validate_app, AppError, HIGH_RISK_APPS, MAX_APP_CHARS,
};
pub use auth::{
    app_not_allowed_result, app_scope_for_tool, authenticate_request, client_identity,
    client_label, extract_bearer, http_error_json, AppScope, AuthDecision, AuthFailure,
    BearerExtract, TOKEN_SCOPE_DENIED,
};
pub use doc::{hash_secret, MAX_TOKENS, MAX_TOKEN_NAME_CHARS};
pub use os::{decode_hex, hex_lower, iso8601_now, secure_random};
pub use store::{
    ClientGrant, CreatedToken, PublicToken, RevokedToken, TokenError, TokenStore, TOKENS_FILE,
    TOKEN_SECRET_PREFIX,
};
pub use trust::{TrustAllowlist, TrustStore, TrustUpdate, TRUST_FILE};
