//! Loopback-only HTTP client helpers for CLI commands talking to the control plane.
#![forbid(unsafe_code)]

use std::time::Duration;

use serde_json::Value;

use crate::CliError;

pub const DEFAULT_URL: &str = "http://127.0.0.1:18790";
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq)]
pub struct HttpReply {
    pub status: u16,
    pub body: Value,
}

/// Validate and normalize a loopback base URL (no path, userinfo, or query).
pub fn normalize_loopback_url(raw: &str) -> Result<String, CliError> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(CliError::InvalidArgs("URL must not be empty".into()));
    }
    if !gd_mcp::origin::is_loopback_origin(trimmed) {
        return Err(CliError::InvalidArgs(format!(
            "URL must be a loopback http(s) origin (got '{trimmed}')"
        )));
    }
    Ok(trimmed.to_string())
}

/// Resolve a client bearer token: `--token`, `--token-env`, or `GOLDENDIVE_MCP_TOKEN`.
/// Never returns an empty token and never logs the value.
pub fn resolve_client_token(
    explicit: Option<&str>,
    env_name: Option<&str>,
) -> Result<Option<String>, CliError> {
    if let Some(token) = explicit {
        if token.is_empty() {
            return Err(CliError::InvalidArgs("--token must not be empty".into()));
        }
        return Ok(Some(token.to_string()));
    }
    if let Some(name) = env_name {
        if name.trim().is_empty() {
            return Err(CliError::InvalidArgs(
                "--token-env must not be empty".into(),
            ));
        }
        return match std::env::var(name) {
            Ok(value) if !value.is_empty() => Ok(Some(value)),
            _ => Err(CliError::InvalidArgs(format!(
                "token environment variable {name} is not set"
            ))),
        };
    }
    Ok(std::env::var(gd_mcp::MCP_TOKEN_ENV)
        .ok()
        .filter(|value| !value.is_empty()))
}

fn parse_method(method: &str) -> Result<reqwest::Method, CliError> {
    reqwest::Method::from_bytes(method.as_bytes())
        .map_err(|_| CliError::InvalidArgs(format!("invalid HTTP method {method}")))
}

/// Issue a JSON request to a loopback control-plane URL.
pub fn request_json(
    method: &str,
    base_url: &str,
    path: &str,
    token: Option<&str>,
    body: Option<&Value>,
    timeout: Duration,
) -> Result<HttpReply, CliError> {
    let base = normalize_loopback_url(base_url)?;
    if !path.starts_with('/') {
        return Err(CliError::InvalidArgs(
            "request path must start with '/'".into(),
        ));
    }
    let url = format!("{base}{path}");
    let http_method = parse_method(method)?;
    let token = token.map(str::to_string);
    let body_text = body.map(|value| value.to_string());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| CliError::Io(format!("cannot build HTTP runtime: {e}")))?;
    let (status, bytes) = runtime.block_on(async move {
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .map_err(|e| CliError::Io(format!("cannot build HTTP client: {}", e.without_url())))?;
        let mut request = client
            .request(http_method, &url)
            .header("Accept", "application/json");
        if let Some(token) = &token {
            request = request.bearer_auth(token);
        }
        if let Some(body_text) = &body_text {
            request = request
                .header("Content-Type", "application/json")
                .body(body_text.clone());
        }
        let response = request.send().await.map_err(|error| {
            if error.is_timeout() {
                CliError::Unavailable(format!("control plane timed out at {base}"))
            } else if error.is_connect() {
                CliError::Unavailable(format!("control plane is not reachable at {base}"))
            } else {
                CliError::Io(format!(
                    "control plane request failed: {}",
                    error.without_url()
                ))
            }
        })?;
        let status = response.status().as_u16();
        let bytes = response.bytes().await.map_err(|error| {
            CliError::Io(format!(
                "failed to read control plane response: {}",
                error.without_url()
            ))
        })?;
        Ok::<_, CliError>((status, bytes))
    })?;
    let body_value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).map_err(|_| {
            CliError::Io(format!(
                "control plane returned non-JSON response (HTTP {status})"
            ))
        })?
    };
    Ok(HttpReply {
        status,
        body: body_value,
    })
}

pub fn expect_success(reply: HttpReply) -> Result<Value, CliError> {
    if (200..300).contains(&reply.status) {
        return Ok(reply.body);
    }
    let mut err = CliError::control(reply.status, &reply.body);
    if matches!(reply.status, 401 | 403) {
        if let CliError::Control { code, .. } = &mut err {
            if code == "control_error" {
                *code = "unauthorized".into();
            }
        }
    }
    Err(err)
}

pub fn get_json(
    base_url: &str,
    path: &str,
    token: Option<&str>,
    timeout: Duration,
) -> Result<Value, CliError> {
    expect_success(request_json("GET", base_url, path, token, None, timeout)?)
}

pub fn post_json(
    base_url: &str,
    path: &str,
    token: Option<&str>,
    body: &Value,
    timeout: Duration,
) -> Result<Value, CliError> {
    expect_success(request_json(
        "POST",
        base_url,
        path,
        token,
        Some(body),
        timeout,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_url_validation_rejects_remote_and_paths() {
        assert_eq!(
            normalize_loopback_url("http://127.0.0.1:18790/").unwrap(),
            "http://127.0.0.1:18790"
        );
        assert_eq!(
            normalize_loopback_url("http://localhost:9").unwrap(),
            "http://localhost:9"
        );
        for bad in [
            "https://evil.example",
            "http://127.0.0.1.evil.example",
            "http://user@localhost:1",
            "http://localhost:1/path",
            "",
            "not-a-url",
        ] {
            assert!(normalize_loopback_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn client_token_resolution_never_leaks_and_handles_env() {
        assert_eq!(
            resolve_client_token(Some("abc"), None).unwrap(),
            Some("abc".into())
        );
        assert!(resolve_client_token(Some(""), None).is_err());
        assert!(resolve_client_token(None, Some("GD_CLI_TEST_UNSET_ENV_XYZ")).is_err());
        std::env::set_var("GD_CLI_TEST_TOKEN_ENV", "from-env-secret");
        let token = resolve_client_token(None, Some("GD_CLI_TEST_TOKEN_ENV")).unwrap();
        std::env::remove_var("GD_CLI_TEST_TOKEN_ENV");
        assert_eq!(token.as_deref(), Some("from-env-secret"));
    }

    #[test]
    fn error_mapping_uses_stable_exit_codes() {
        let reply = HttpReply {
            status: 409,
            body: serde_json::json!({"error": {"code": "run_in_progress", "message": "busy"}}),
        };
        let err = expect_success(reply).unwrap_err();
        assert_eq!(err.exit_code(), 4);
        assert_eq!(err.code(), "run_in_progress");
        let reply = HttpReply {
            status: 503,
            body: serde_json::json!({"error": {"code": "helper_unavailable", "message": "down"}}),
        };
        let err = expect_success(reply).unwrap_err();
        assert_eq!(err.exit_code(), 3);
        let reply = HttpReply {
            status: 401,
            body: Value::Null,
        };
        assert_eq!(expect_success(reply).unwrap_err().exit_code(), 5);
    }
}
