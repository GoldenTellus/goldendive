//! Loopback DevTools endpoint discovery (`/json/version`, `/json/list`).
use serde_json::Value;

use crate::browser::error::BrowserError;

use super::http_get::{get_json, CdpTimeouts};
use super::loopback::{
    is_actionable_target_url, parse_loopback_endpoint, sanitize_url, validate_devtools_ws_url,
    LoopbackEndpoint,
};

/// Default Chromium/Chrome remote-debugging endpoint (callers must opt in).
pub const DEFAULT_DEVTOOLS_ENDPOINT: &str = "127.0.0.1:9222";
const MAX_TARGET_ID_CHARS: usize = 256;
const MAX_TITLE_CHARS: usize = 256;

/// Validated loopback DevTools HTTP endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevtoolsEndpoint {
    inner: LoopbackEndpoint,
}

impl DevtoolsEndpoint {
    pub fn parse(raw: &str) -> Result<Self, BrowserError> {
        Ok(Self {
            inner: parse_loopback_endpoint(raw)?,
        })
    }

    pub fn host(&self) -> &str {
        &self.inner.host
    }

    pub fn port(&self) -> u16 {
        self.inner.port
    }

    pub fn base_url(&self) -> String {
        self.inner.base_url()
    }

    /// `GET /json/version` (returns the decoded JSON object).
    pub fn fetch_version(&self, timeouts: CdpTimeouts) -> Result<Value, BrowserError> {
        let value = get_json(&self.inner, "/json/version", timeouts)?;
        if !value.is_object() {
            return Err(BrowserError::new(
                "cdp_invalid_response",
                "DevTools /json/version must return a JSON object",
            ));
        }
        Ok(value)
    }

    /// `GET /json/list` filtered to actionable page targets with a valid
    /// loopback websocket debugger URL. Non-page targets and non-http(s) URLs
    /// (`chrome://`, `file://`, `devtools://`, ...) are ignored.
    pub fn list_targets(&self, timeouts: CdpTimeouts) -> Result<Vec<CdpTarget>, BrowserError> {
        let value = get_json(&self.inner, "/json/list", timeouts)?;
        let items = value.as_array().ok_or_else(|| {
            BrowserError::new(
                "cdp_invalid_response",
                "DevTools /json/list must return a JSON array",
            )
        })?;
        let mut targets = Vec::new();
        for item in items {
            if let Some(target) = CdpTarget::parse(item) {
                targets.push(target);
            }
        }
        Ok(targets)
    }

    /// Actionable page targets; empty list yields `cdp_no_target`.
    pub fn page_targets(&self, timeouts: CdpTimeouts) -> Result<Vec<CdpTarget>, BrowserError> {
        let targets = self.list_targets(timeouts)?;
        if targets.is_empty() {
            return Err(BrowserError::new(
                "cdp_no_target",
                "no page target with a loopback websocket endpoint is available",
            ));
        }
        Ok(targets)
    }
}

/// One validated browser page target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CdpTarget {
    pub id: String,
    pub title: String,
    pub url: String,
    pub ws_url: String,
}

impl CdpTarget {
    fn parse(item: &Value) -> Option<Self> {
        let object = item.as_object()?;
        if object.get("type").and_then(Value::as_str) != Some("page") {
            return None;
        }
        let id = bounded_text(
            object.get("id").and_then(Value::as_str)?,
            MAX_TARGET_ID_CHARS,
        )?;
        if !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            return None;
        }
        let raw_url = object
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !is_actionable_target_url(raw_url) {
            return None;
        }
        let ws_raw = object.get("webSocketDebuggerUrl").and_then(Value::as_str)?;
        let ws_url = validate_devtools_ws_url(ws_raw).ok()?;
        if !ws_url.ends_with(&format!("/devtools/page/{id}")) {
            return None;
        }
        let title = object
            .get("title")
            .and_then(Value::as_str)
            .map(|value| truncate_clean(value, MAX_TITLE_CHARS))
            .unwrap_or_default();
        Some(Self {
            id,
            title,
            url: sanitize_url(raw_url),
            ws_url,
        })
    }
}

fn bounded_text(raw: &str, max_chars: usize) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.chars().any(char::is_control)
        || trimmed.chars().count() > max_chars
    {
        return None;
    }
    Some(trimmed.to_string())
}

fn truncate_clean(raw: &str, max_chars: usize) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .take(max_chars)
        .collect()
}
