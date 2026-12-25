//! Request authentication (master bearer + per-client tokens), app-scope
//! helpers and the stable machine-readable denial/error payloads.
use serde_json::{json, Value};

use super::store::ClientGrant;
use crate::http::{header_count, header_value};
use crate::policy::{AuthPolicy, HttpPolicy};
use crate::registry::{CallIdentity, ToolResult};

pub const TOKEN_SCOPE_DENIED: &str = "token_scope_denied";

/// Parsed `Authorization` header state (distinguishes absent vs malformed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BearerExtract {
    Absent,
    Token(String),
    Malformed,
}

/// Parse `Authorization: Bearer <secret>`; scheme is case-insensitive, the
/// secret must be a single non-whitespace token.
pub fn extract_bearer(header: Option<&str>) -> BearerExtract {
    let Some(value) = header else {
        return BearerExtract::Absent;
    };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return BearerExtract::Malformed;
    }
    let mut parts = trimmed.splitn(2, |c: char| c.is_whitespace());
    let scheme = parts.next().unwrap_or("");
    if !scheme.eq_ignore_ascii_case("bearer") {
        return BearerExtract::Malformed;
    }
    let Some(rest) = parts.next() else {
        return BearerExtract::Malformed;
    };
    let token = rest.trim();
    if token.is_empty() || token.chars().any(char::is_whitespace) {
        return BearerExtract::Malformed;
    }
    BearerExtract::Token(token.to_string())
}

/// Successful authentication outcome. Open/Master are unrestricted; Client is
/// scoped to the token's `allowedApps` and rejected on non-`/mcp` routes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthDecision {
    Open,
    Master,
    Client(ClientGrant),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthFailure {
    pub status: u16,
    pub code: &'static str,
    pub message: &'static str,
}

impl AuthFailure {
    fn unauthorized() -> Self {
        Self {
            status: 401,
            code: "unauthorized",
            message: "Bearer token required",
        }
    }

    fn invalid() -> Self {
        Self {
            status: 401,
            code: "invalid_token",
            message: "Invalid or revoked bearer token",
        }
    }
}

/// Resolve the request's bearer credential against the master token and the
/// per-client token store. Missing token store preserves the legacy loopback
/// behavior (an Authorization header is ignored when no auth is configured);
/// when a store is configured, any unknown/revoked bearer is `401 invalid_token`.
pub fn authenticate_request(
    policy: &HttpPolicy,
    headers: &[(String, String)],
) -> Result<AuthDecision, AuthFailure> {
    if header_count(headers, "authorization") > 1 {
        return Err(AuthFailure::invalid());
    }
    let header = header_value(headers, "authorization");
    // Preserve the exact master-token behavior: `Bearer <token>` with a
    // case-sensitive scheme and no trailing whitespace.
    if matches!(policy.auth, AuthPolicy::Bearer(_)) && policy.auth.verify(header) {
        return Ok(AuthDecision::Master);
    }
    match extract_bearer(header) {
        BearerExtract::Absent => {
            if matches!(policy.auth, AuthPolicy::Bearer(_)) {
                Err(AuthFailure::unauthorized())
            } else {
                Ok(AuthDecision::Open)
            }
        }
        BearerExtract::Malformed => Err(AuthFailure::invalid()),
        BearerExtract::Token(secret) => {
            if let Some(store) = &policy.client_tokens {
                match store.verify_secret(&secret) {
                    Ok(Some(grant)) => return Ok(AuthDecision::Client(grant)),
                    Ok(None) => return Err(AuthFailure::invalid()),
                    Err(error) => {
                        // Corrupt/unreadable store must deny all per-client tokens.
                        eprintln!("gd-mcp client tokens: {error}");
                        return Err(AuthFailure::invalid());
                    }
                }
            }
            if matches!(policy.auth, AuthPolicy::None) {
                Ok(AuthDecision::Open)
            } else {
                Err(AuthFailure::invalid())
            }
        }
    }
}

/// Stable HTTP error JSON (`{"ok":false,"error":{"code","message"}}`).
pub fn http_error_json(code: &str, message: &str) -> String {
    json!({"ok": false, "error": {"code": code, "message": message}}).to_string()
}

/// Derive the client label for owner fallback from `x-goldendive-client` or
/// `?client=`, sanitized and bounded; defaults to `"unknown"`.
pub fn client_label(headers: &[(String, String)], query: Option<&str>) -> String {
    let raw = header_value(headers, "x-goldendive-client")
        .or_else(|| query.and_then(query_client))
        .unwrap_or("");
    sanitize_label(raw)
}

fn query_client(query: &str) -> Option<&str> {
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("client="))
}

fn sanitize_label(raw: &str) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    if clean.is_empty() {
        "unknown".into()
    } else {
        clean
    }
}

/// Build the request identity for a per-client token; `owner` falls back to
/// `token:<id>:<client>` (no session id is involved on this stateless path).
pub fn client_identity(
    grant: &ClientGrant,
    headers: &[(String, String)],
    query: Option<&str>,
) -> CallIdentity {
    let label = client_label(headers, query);
    CallIdentity::client(&grant.id, &grant.name, &grant.allowed_apps, &label)
}

/// Which apps a tool call targets for client-token scope enforcement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppScope {
    Unscoped,
    Required(Vec<Option<String>>),
    Denied(&'static str),
}

pub fn app_scope_for_tool(name: &str, args: &Value) -> AppScope {
    match name {
        "observe" | "act" => AppScope::Required(vec![arg_app(args)]),
        "act_together" => {
            let plans = args.get("plans").and_then(Value::as_array);
            let apps = plans
                .map(|items| {
                    items
                        .iter()
                        .map(|plan| plan.get("app").and_then(Value::as_str).and_then(nonempty))
                        .collect()
                })
                .unwrap_or_default();
            AppScope::Required(apps)
        }
        "run_task" => AppScope::Denied("run_task is not available for app-scoped client tokens"),
        _ => AppScope::Unscoped,
    }
}

fn arg_app(args: &Value) -> Option<String> {
    args.get("app").and_then(Value::as_str).and_then(nonempty)
}

fn nonempty(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Stable MCP tool denial result (`isError: true`) carrying the same JSON in
/// `content[0].text` and `structuredContent`; never enumerates allowed apps.
pub fn app_not_allowed_result(
    identity: &CallIdentity,
    app: Option<&str>,
    resolved: Option<&str>,
    message: impl Into<String>,
) -> ToolResult {
    let error = message.into();
    let payload = json!({
        "ok": false,
        "error": error,
        "error_code": TOKEN_SCOPE_DENIED,
        "code": TOKEN_SCOPE_DENIED,
        "reason": "app_not_allowed",
        "app": app,
        "resolved_app": resolved,
        "token_id": identity.token_id,
        "owner": identity.owner,
    });
    ToolResult {
        content: payload.to_string(),
        structured_content: Some(payload),
        is_error: true,
    }
}
