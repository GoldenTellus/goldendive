//! Bounded, timeout-enforced blocking JSON POST helper for vision providers.

use std::io::Read;
use std::time::Duration;

use reqwest::blocking::{Client, Response};
use reqwest::header::{HeaderName, HeaderValue};
use reqwest::Url;
use serde_json::Value;

use crate::error::truncate_chars;
use crate::provider::MAX_ERROR_BODY_CHARS;
use crate::VisionError;

/// Shorten an error body, strip control characters and redact the API key.
pub(crate) fn sanitize_body(raw: &str, secret: &str) -> String {
    let mut text = raw.to_string();
    if !secret.is_empty() {
        text = text.replace(secret, "[redacted]");
    }
    let normalized: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let compact = normalized.split_whitespace().collect::<Vec<_>>().join(" ");
    truncate_chars(&compact, MAX_ERROR_BODY_CHARS)
}

fn map_send_error(err: reqwest::Error, timeout_ms: u64) -> VisionError {
    if err.is_timeout() {
        VisionError::new(
            "timeout",
            format!("request timed out after {} ms", timeout_ms.max(1)),
        )
    } else if err.is_connect() {
        VisionError::new("request_failed", "failed to connect to provider")
    } else {
        VisionError::new(
            "request_failed",
            format!("request failed: {}", err.without_url()),
        )
    }
}

fn read_bounded(
    response: Response,
    max_bytes: usize,
    timeout: Duration,
) -> Result<Vec<u8>, VisionError> {
    if let Some(length) = response.content_length() {
        if length > max_bytes as u64 {
            return Err(VisionError::new(
                "response_too_large",
                format!("response exceeds {} bytes", max_bytes),
            ));
        }
    }
    let mut body = Vec::new();
    let limit = (max_bytes as u64).saturating_add(1);
    let started = std::time::Instant::now();
    response.take(limit).read_to_end(&mut body).map_err(|err| {
        let nested_timeout = err
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<reqwest::Error>())
            .is_some_and(reqwest::Error::is_timeout);
        if err.kind() == std::io::ErrorKind::TimedOut
            || nested_timeout
            || started.elapsed() >= timeout
        {
            VisionError::new("timeout", "timed out while reading provider response")
        } else {
            VisionError::new("request_failed", "failed to read provider response")
        }
    })?;
    if body.len() > max_bytes {
        return Err(VisionError::new(
            "response_too_large",
            format!("response exceeds {} bytes", max_bytes),
        ));
    }
    Ok(body)
}

/// POST a JSON body with custom headers, enforcing a request timeout, no
/// redirects, bounded response size and sanitized errors.
pub(crate) fn post_json(
    url: &Url,
    headers: &[(&str, String)],
    body: &Value,
    timeout_ms: u64,
    max_response_bytes: usize,
    secret: &str,
) -> Result<Value, VisionError> {
    let timeout = Duration::from_millis(timeout_ms.max(1));
    let client = Client::builder()
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|err| {
            VisionError::new(
                "request_failed",
                format!("failed to build HTTP client: {}", err.without_url()),
            )
        })?;
    let mut request = client.post(url.clone()).json(body);
    for (name, value) in headers {
        let header_name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| {
            VisionError::new(
                "invalid_header",
                format!("invalid HTTP header name: {name}"),
            )
        })?;
        let header_value = HeaderValue::from_str(value).map_err(|_| {
            VisionError::new(
                "invalid_header",
                format!("invalid HTTP header value for {name}"),
            )
        })?;
        request = request.header(header_name, header_value);
    }
    let response = request
        .send()
        .map_err(|err| map_send_error(err, timeout_ms))?;
    let status = response.status();
    if !status.is_success() {
        let raw = read_bounded(response, max_response_bytes.min(4096), timeout)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default();
        let clean = sanitize_body(&raw, secret);
        let message = if clean.is_empty() {
            format!("provider returned HTTP {}", status.as_u16())
        } else {
            format!("provider returned HTTP {}: {}", status.as_u16(), clean)
        };
        return Err(VisionError::new("http_status", message));
    }
    let bytes = read_bounded(response, max_response_bytes, timeout)?;
    serde_json::from_slice(&bytes)
        .map_err(|_| VisionError::new("invalid_response", "provider returned malformed JSON"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_bodies_and_redacts_secrets() {
        let raw = "bad key sk-secret\n\tplease retry";
        let clean = sanitize_body(raw, "sk-secret");
        assert_eq!(clean, "bad key [redacted] please retry");
        assert!(!clean.contains("sk-secret"));
        let long = sanitize_body(&"x".repeat(500), "unused");
        assert_eq!(long.chars().count(), MAX_ERROR_BODY_CHARS);
    }
}
