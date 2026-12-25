//! Control-plane `/browsers` router: read-only status plus App-source writes.
use serde_json::{json, Value};

use crate::http::{content_type_ok, empty, json_response, HttpResponse, MAX_HTTP_BODY_BYTES};

use super::config::{BrowserId, BrowserSource};
use super::error::BrowserError;
use super::policy::BrowserPolicy;

pub const BROWSERS_PATH: &str = "/browsers";

/// Handle `GET /browsers` (status) and `POST /browsers` (App-only mutations).
pub fn handle_browsers_request(
    policy: Option<&BrowserPolicy>,
    method: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> HttpResponse {
    if !matches!(method, "GET" | "POST") {
        let mut response = empty(405);
        response.headers.push(("Allow".into(), "GET, POST".into()));
        return response;
    }
    let Some(policy) = policy else {
        return error_response(
            503,
            "browsers_unavailable",
            "browser policy is not wired to this control plane",
        );
    };
    match method {
        "GET" => ok_json(policy.status_json()),
        "POST" => match apply_write(policy, headers, body) {
            Ok(value) => ok_json(value),
            Err(error) => map_error(error),
        },
        _ => {
            let mut response = empty(405);
            response.headers.push(("Allow".into(), "GET, POST".into()));
            response
        }
    }
}

fn apply_write(
    policy: &BrowserPolicy,
    headers: &[(String, String)],
    body: &[u8],
) -> Result<Value, BrowserError> {
    let value = parse_body(headers, body)?;
    if let Some(source) = value.get("source").and_then(Value::as_str) {
        if !source.eq_ignore_ascii_case("app") {
            return Err(BrowserError::new(
                "browser_policy_app_only",
                "browser policy writes require the App source",
            ));
        }
    }
    let action = value
        .get("action")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|action| !action.is_empty())
        .ok_or_else(|| BrowserError::new("invalid_args", "action is required"))?;
    let source = BrowserSource::App;
    match action {
        "enable" | "disable" => {
            let browser = parse_browser(&value)?;
            if action == "enable" {
                policy.enable(browser, source)?;
            } else {
                policy.disable(browser, source)?;
            }
        }
        "ack" | "ack_first_use" | "ack-first-use" => policy.ack_first_use(source)?,
        "mcp_grant" | "grant_mcp" | "grant-mcp" => policy.mcp_grant(source)?,
        "revoke_mcp_grant" | "revoke-mcp-grant" => policy.revoke_mcp_grant(source)?,
        _ => {
            return Err(BrowserError::new(
                "invalid_args",
                "unknown browsers action; expected enable, disable, ack, grant-mcp or revoke-mcp-grant",
            ));
        }
    }
    Ok(policy.status_json())
}

fn parse_browser(value: &Value) -> Result<BrowserId, BrowserError> {
    let raw = value
        .get("browser")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|raw| !raw.is_empty())
        .ok_or_else(|| BrowserError::new("invalid_args", "browser is required"))?;
    BrowserId::parse(raw).ok_or_else(|| {
        BrowserError::new(
            "invalid_args",
            "browser must be one of chrome, chromium, edge, brave, arc or safari",
        )
    })
}

fn parse_body(headers: &[(String, String)], body: &[u8]) -> Result<Value, BrowserError> {
    if !content_type_ok(headers) {
        return Err(BrowserError::new(
            "unsupported_media_type",
            "Content-Type must be application/json",
        ));
    }
    if body.len() > MAX_HTTP_BODY_BYTES {
        return Err(BrowserError::new(
            "payload_too_large",
            "request body is too large",
        ));
    }
    let value: Value = serde_json::from_slice(body)
        .map_err(|_| BrowserError::new("invalid_args", "body must be valid JSON"))?;
    if !value.is_object() {
        return Err(BrowserError::new(
            "invalid_args",
            "body must be a JSON object",
        ));
    }
    Ok(value)
}

fn map_error(error: BrowserError) -> HttpResponse {
    let status = match error.code {
        "invalid_args" => 400,
        "browser_policy_app_only" => 403,
        "unsupported_media_type" => 415,
        "payload_too_large" => 413,
        _ => 500,
    };
    error_response(status, error.code, &error.message)
}

fn ok_json(value: Value) -> HttpResponse {
    json_response(200, value.to_string().into_bytes())
}

fn error_response(status: u16, code: &str, message: &str) -> HttpResponse {
    json_response(
        status,
        json!({"error": {"code": code, "message": message}})
            .to_string()
            .into_bytes(),
    )
}
