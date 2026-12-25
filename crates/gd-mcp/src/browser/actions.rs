//! Validated browser action inputs and fixed-template execution over CDP.
use serde_json::{json, Value};

use crate::browser::error::BrowserError;

use super::cdp::CdpClient;
use super::js;

pub const MAX_CLICK_TEXT_CHARS: usize = 256;
pub const MAX_TYPE_TEXT_CHARS: usize = 4096;
pub const MAX_URL_CHARS: usize = 2048;
/// Bound for the value of one input field after typing (existing + new text).
pub const MAX_INPUT_VALUE_CHARS: usize = 65536;

/// Validate and normalize text used to locate/click a visible element.
pub fn validate_click_text(raw: &str) -> Result<String, BrowserError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(BrowserError::new(
            "invalid_args",
            "click text must not be empty",
        ));
    }
    if trimmed.chars().count() > MAX_CLICK_TEXT_CHARS {
        return Err(BrowserError::new(
            "browser_text_too_long",
            format!("click text exceeds {MAX_CLICK_TEXT_CHARS} characters"),
        ));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(BrowserError::new(
            "invalid_args",
            "click text must not contain control characters",
        ));
    }
    Ok(trimmed.to_string())
}

/// Validate text to type: bounded length, no disallowed control characters.
pub fn validate_type_text(raw: &str) -> Result<String, BrowserError> {
    if raw.is_empty() {
        return Err(BrowserError::new(
            "invalid_args",
            "typed text must not be empty",
        ));
    }
    if raw.chars().count() > MAX_TYPE_TEXT_CHARS {
        return Err(BrowserError::new(
            "browser_text_too_long",
            format!("typed text exceeds {MAX_TYPE_TEXT_CHARS} characters"),
        ));
    }
    if raw
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
    {
        return Err(BrowserError::new(
            "invalid_args",
            "typed text contains disallowed control characters",
        ));
    }
    Ok(raw.to_string())
}

/// Validate a navigation URL: http/https only, no credentials, bounded length,
/// IDN hosts normalized via the URL parser; `file://`, `chrome://`, etc. refused.
pub fn validate_navigate_url(raw: &str) -> Result<String, BrowserError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(BrowserError::new(
            "browser_invalid_url",
            "URL must not be empty",
        ));
    }
    if trimmed.chars().count() > MAX_URL_CHARS {
        return Err(BrowserError::new(
            "browser_invalid_url",
            format!("URL exceeds {MAX_URL_CHARS} characters"),
        ));
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(BrowserError::new(
            "browser_invalid_url",
            "URL must not contain whitespace or control characters",
        ));
    }
    let parsed = reqwest::Url::parse(trimmed)
        .map_err(|_| BrowserError::new("browser_invalid_url", "URL is not valid"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(BrowserError::new(
            "browser_invalid_url",
            "only http and https URLs are allowed",
        ));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(BrowserError::new(
            "browser_invalid_url",
            "URLs containing credentials are not allowed",
        ));
    }
    if parsed.host_str().is_none() {
        return Err(BrowserError::new(
            "browser_invalid_url",
            "URL must include a host",
        ));
    }
    Ok(parsed.to_string())
}

/// Click the first visible element matching validated `text` (text, aria-label
/// or `content` attribute). Never clicks password inputs.
pub fn click_text(client: &mut CdpClient, text: &str) -> Result<Value, BrowserError> {
    let result = client.evaluate(&js::click_text_script(text))?;
    let object = result.as_object();
    let ok = object
        .and_then(|object| object.get("ok"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if ok {
        let tag: String = object
            .and_then(|object| object.get("tag"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .chars()
            .take(32)
            .collect::<String>()
            .to_ascii_lowercase();
        return Ok(json!({"clicked": true, "tag": tag}));
    }
    let reason = object
        .and_then(|object| object.get("reason"))
        .and_then(Value::as_str)
        .unwrap_or("failed");
    Err(match reason {
        "not_found" => BrowserError::new(
            "browser_element_not_found",
            "no visible element matched the requested text",
        ),
        "empty" => BrowserError::new("invalid_args", "click text must not be empty"),
        "secure_field" => BrowserError::new(
            "browser_secure_field",
            "refusing to act on a password field",
        ),
        _ => BrowserError::new("browser_action_failed", "click_text action failed"),
    })
}

/// Type validated `text` into the focused editable field. Password inputs are
/// refused before and inside the page; only `{typed, length}` is returned.
pub fn type_text(client: &mut CdpClient, text: &str) -> Result<Value, BrowserError> {
    let result = client.evaluate(&js::type_text_script(text, MAX_INPUT_VALUE_CHARS))?;
    let object = result.as_object();
    let ok = object
        .and_then(|object| object.get("ok"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if ok {
        let length = object
            .and_then(|object| object.get("length"))
            .and_then(Value::as_u64)
            .unwrap_or_else(|| text.chars().count() as u64);
        return Ok(json!({"typed": true, "length": length}));
    }
    let reason = object
        .and_then(|object| object.get("reason"))
        .and_then(Value::as_str)
        .unwrap_or("failed");
    Err(match reason {
        "secure_field" => BrowserError::new(
            "browser_secure_field",
            "refusing to type into a password field",
        ),
        "no_focus" => BrowserError::new(
            "browser_no_focus",
            "no editable field is focused in the page",
        ),
        "not_editable" => BrowserError::new(
            "browser_not_editable",
            "the focused element is not an editable field",
        ),
        "too_long" => BrowserError::new(
            "browser_text_too_long",
            "typed text would exceed the field length limit",
        ),
        "insert_failed" => BrowserError::new("browser_action_failed", "typing failed"),
        _ => BrowserError::new("browser_action_failed", "type action failed"),
    })
}

/// Navigate a leased tab to a validated http/https URL.
pub fn navigate(client: &mut CdpClient, url: &str) -> Result<Value, BrowserError> {
    let result = client.call("Page.navigate", json!({"url": url}))?;
    if let Some(error_text) = result
        .get("errorText")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
    {
        return Err(BrowserError::new(
            "browser_action_failed",
            format!("navigation failed: {error_text}"),
        ));
    }
    Ok(json!({
        "navigated": true,
        "url": url,
        "frame_id": result.get("frameId").cloned().unwrap_or(Value::Null),
    }))
}
