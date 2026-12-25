//! Loopback-only endpoint and URL validation for CDP discovery and websockets.
use std::net::IpAddr;

use crate::browser::error::BrowserError;

pub const MAX_ENDPOINT_CHARS: usize = 512;
pub const MAX_WS_URL_CHARS: usize = 2048;

/// Parsed loopback DevTools HTTP authority (`host:port`, no credentials/path).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopbackEndpoint {
    pub host: String,
    pub port: u16,
}

impl LoopbackEndpoint {
    /// Authority as it appears in a URL/Host header (brackets IPv6).
    pub fn host_header(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    pub fn base_url(&self) -> String {
        format!("http://{}", self.host_header())
    }
}

/// Parse `host:port` or `http://host:port` and require a loopback host,
/// no credentials, no path/query/fragment and an explicit non-zero port.
pub fn parse_loopback_endpoint(raw: &str) -> Result<LoopbackEndpoint, BrowserError> {
    let trimmed = raw.trim();
    validate_url_text(trimmed, MAX_ENDPOINT_CHARS, "DevTools endpoint")?;
    if trimmed.contains('@') {
        return Err(credentials_error());
    }
    let rest = match trimmed.strip_prefix("http://") {
        Some(rest) => rest,
        None if trimmed.contains("://") => {
            return Err(BrowserError::new(
                "cdp_invalid_url",
                "DevTools endpoint must be loopback http://host:port",
            ));
        }
        None => trimmed,
    };
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    if rest.is_empty() || rest.contains(['/', '?', '#']) {
        return Err(BrowserError::new(
            "cdp_invalid_url",
            "DevTools endpoint must be loopback host:port without a path, query or fragment",
        ));
    }
    if rest.starts_with('[') {
        let inner = rest
            .strip_prefix('[')
            .and_then(|value| value.split_once(']'))
            .ok_or_else(invalid_endpoint)?;
        let (host, tail) = inner;
        let port_text = tail.strip_prefix(':').ok_or_else(invalid_endpoint)?;
        let port = parse_port(port_text)?;
        let address: std::net::Ipv6Addr = host.parse().map_err(|_| invalid_endpoint())?;
        if !address.is_loopback() {
            return Err(loopback_error());
        }
        return Ok(LoopbackEndpoint {
            host: address.to_string(),
            port,
        });
    }
    let (host_raw, port_text) = rest.rsplit_once(':').ok_or_else(|| {
        BrowserError::new(
            "cdp_invalid_url",
            "DevTools endpoint requires an explicit port",
        )
    })?;
    if host_raw.is_empty() || host_raw.contains(':') {
        return Err(invalid_endpoint());
    }
    let port = parse_port(port_text)?;
    let host = normalize_loopback_host(host_raw)?;
    Ok(LoopbackEndpoint { host, port })
}

/// Validate a `ws://` loopback page debugger URL and return a canonical form.
pub fn validate_devtools_ws_url(raw: &str) -> Result<String, BrowserError> {
    let trimmed = raw.trim();
    validate_url_text(trimmed, MAX_WS_URL_CHARS, "CDP websocket URL")?;
    if trimmed.contains('@') {
        return Err(credentials_error());
    }
    let Some(rest) = trimmed.strip_prefix("ws://") else {
        return Err(BrowserError::new(
            "cdp_invalid_url",
            "CDP websocket URL must use loopback ws://",
        ));
    };
    let (authority, path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, format!("/{path}")),
        None => (rest, String::new()),
    };
    if authority.is_empty() || authority.contains(['?', '#']) {
        return Err(invalid_endpoint());
    }
    let endpoint = parse_loopback_endpoint(&format!("http://{authority}"))?;
    if !path.starts_with("/devtools/page/") {
        return Err(BrowserError::new(
            "cdp_invalid_url",
            "CDP websocket URL must target a /devtools/page/ endpoint",
        ));
    }
    let target_id = &path["/devtools/page/".len()..];
    if target_id.is_empty()
        || !target_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(BrowserError::new(
            "cdp_invalid_url",
            "CDP websocket URL has an invalid page target id",
        ));
    }
    Ok(format!("ws://{}{path}", endpoint.host_header()))
}

/// Whether a target URL is safe/eligible for browser control: `http`/`https`
/// or `about:blank` only (never `chrome://`, `file://`, `devtools://`, etc.).
pub fn is_actionable_target_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) || trimmed.chars().count() > 2048
    {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower == "about:blank"
}

/// Remove URL userinfo and control characters before returning/displaying a URL.
pub fn sanitize_url(raw: &str) -> String {
    let clean: String = raw.chars().filter(|c| !c.is_control()).take(2048).collect();
    if let Some((scheme, rest)) = clean.split_once("://") {
        let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        if let Some(at) = rest[..authority_end].rfind('@') {
            return format!("{scheme}://{}", &rest[at + 1..]);
        }
    }
    clean
}

fn validate_url_text(value: &str, max_chars: usize, label: &str) -> Result<(), BrowserError> {
    if value.is_empty() {
        return Err(BrowserError::new(
            "cdp_invalid_url",
            format!("{label} must not be empty"),
        ));
    }
    if value.chars().count() > max_chars {
        return Err(BrowserError::new(
            "cdp_invalid_url",
            format!("{label} is too long"),
        ));
    }
    if value.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(BrowserError::new(
            "cdp_invalid_url",
            format!("{label} must not contain whitespace or control characters"),
        ));
    }
    Ok(())
}

fn parse_port(raw: &str) -> Result<u16, BrowserError> {
    if raw.is_empty() || !raw.chars().all(|c| c.is_ascii_digit()) {
        return Err(invalid_endpoint());
    }
    let port: u16 = raw.parse().map_err(|_| invalid_endpoint())?;
    if port == 0 {
        return Err(invalid_endpoint());
    }
    Ok(port)
}

fn normalize_loopback_host(raw: &str) -> Result<String, BrowserError> {
    let host = raw.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return Err(invalid_endpoint());
    }
    if host == "localhost" {
        return Ok(host);
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        if ip.is_loopback() {
            return Ok(ip.to_string());
        }
        return Err(loopback_error());
    }
    if host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
    {
        return Err(loopback_error());
    }
    Err(invalid_endpoint())
}

fn invalid_endpoint() -> BrowserError {
    BrowserError::new("cdp_invalid_url", "invalid DevTools endpoint")
}

fn loopback_error() -> BrowserError {
    BrowserError::new(
        "cdp_loopback_required",
        "CDP endpoints must use a loopback host (127.0.0.1, localhost or [::1])",
    )
}

fn credentials_error() -> BrowserError {
    BrowserError::new(
        "cdp_credentials_rejected",
        "CDP URLs must not contain credentials",
    )
}
