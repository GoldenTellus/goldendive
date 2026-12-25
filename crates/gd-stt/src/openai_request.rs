//! Endpoint validation/normalization and manual multipart/form-data encoding for
//! OpenAI-compatible `/audio/transcriptions` requests (no extra deps).

use std::io::Write as _;
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::Url;

const TRANSCRIPTIONS_PATH: &str = "/audio/transcriptions";

pub(crate) fn has_control_chars(value: &str) -> bool {
    value.chars().any(char::is_control)
}

fn normalize_host(host: &str) -> String {
    host.trim_end_matches('.').to_ascii_lowercase()
}

fn is_loopback_host(host: &str) -> bool {
    let host = normalize_host(host);
    if host == "localhost" {
        return true;
    }
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    bare.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Validate an OpenAI-compatible endpoint and point it at `/audio/transcriptions`.
///
/// HTTPS is required outside loopback hosts; embedded credentials, control
/// characters, queries and fragments are rejected.
pub(crate) fn normalize_endpoint(raw: &str) -> Result<Url, String> {
    if raw.is_empty() {
        return Err("stt endpoint must not be empty".into());
    }
    if raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("stt endpoint contains invalid characters".into());
    }
    if let Some((_, authority)) = raw.split_once("://") {
        if authority.is_empty() || authority.starts_with('/') {
            return Err("stt endpoint must include a host".into());
        }
    }
    let mut url = Url::parse(raw).map_err(|_| "stt endpoint is not a valid URL".to_string())?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err("stt endpoint must not contain embedded credentials".into());
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err("stt endpoint must not include a query or fragment".into());
    }
    let scheme = url.scheme().to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return Err(format!("unsupported stt endpoint scheme: {scheme}"));
    }
    let host = url
        .host_str()
        .ok_or_else(|| "stt endpoint must include a host".to_string())?
        .to_string();
    if host.is_empty() {
        return Err("stt endpoint must include a host".into());
    }
    if scheme == "http" && !is_loopback_host(&host) {
        return Err("insecure http stt endpoint is allowed only for loopback hosts".into());
    }
    let trimmed = url.path().trim_end_matches('/');
    let path = if trimmed.ends_with(TRANSCRIPTIONS_PATH) {
        trimmed.to_string()
    } else if trimmed.is_empty() {
        TRANSCRIPTIONS_PATH.to_string()
    } else {
        format!("{trimmed}{TRANSCRIPTIONS_PATH}")
    };
    url.set_path(&path);
    Ok(url)
}

pub(crate) struct MultipartForm {
    pub content_type: String,
    pub bytes: Vec<u8>,
}

static BOUNDARY_COUNTER: AtomicU64 = AtomicU64::new(0);

fn next_boundary() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = BOUNDARY_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("----goldendive-stt-{nanos:032x}{seq:016x}")
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack.len() >= needle.len()
        && haystack.windows(needle.len()).any(|w| w == needle)
}

fn push_text_field(body: &mut Vec<u8>, boundary: &str, name: &str, value: &str) {
    let _ = write!(
        body,
        "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
    );
}

/// Encode `model`, optional `language` and an `audio.wav` file as multipart/form-data.
pub(crate) fn multipart_form(model: &str, language: Option<&str>, wav: &[u8]) -> MultipartForm {
    let mut boundary = next_boundary();
    while contains(model.as_bytes(), boundary.as_bytes())
        || language.is_some_and(|lang| contains(lang.as_bytes(), boundary.as_bytes()))
        || contains(wav, boundary.as_bytes())
    {
        boundary = next_boundary();
    }
    let mut bytes = Vec::with_capacity(
        wav.len() + model.len() + language.map_or(0, str::len) + boundary.len() * 4 + 256,
    );
    push_text_field(&mut bytes, &boundary, "model", model);
    if let Some(language) = language {
        push_text_field(&mut bytes, &boundary, "language", language);
    }
    let _ = write!(
        bytes,
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
    );
    bytes.extend_from_slice(wav);
    let _ = write!(bytes, "\r\n--{boundary}--\r\n");
    MultipartForm {
        content_type: format!("multipart/form-data; boundary={boundary}"),
        bytes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_normalization_adds_transcriptions_path() {
        assert_eq!(
            normalize_endpoint("https://api.openai.com/v1")
                .unwrap()
                .as_str(),
            "https://api.openai.com/v1/audio/transcriptions"
        );
        assert_eq!(
            normalize_endpoint("https://api.openai.com/v1/")
                .unwrap()
                .as_str(),
            "https://api.openai.com/v1/audio/transcriptions"
        );
        assert_eq!(
            normalize_endpoint("https://api.groq.com/openai/v1/audio/transcriptions/")
                .unwrap()
                .as_str(),
            "https://api.groq.com/openai/v1/audio/transcriptions"
        );
        assert_eq!(
            normalize_endpoint("http://127.0.0.1:9").unwrap().as_str(),
            "http://127.0.0.1:9/audio/transcriptions"
        );
        assert_eq!(
            normalize_endpoint("http://localhost:9/v1")
                .unwrap()
                .as_str(),
            "http://localhost:9/v1/audio/transcriptions"
        );
        assert_eq!(
            normalize_endpoint("http://[::1]:9").unwrap().as_str(),
            "http://[::1]:9/audio/transcriptions"
        );
    }

    #[test]
    fn endpoint_rejects_insecure_and_malformed_urls() {
        for bad in [
            "http://api.openai.com/v1",
            "ftp://api.openai.com/v1",
            "https://user:pass@api.openai.com/v1",
            "https://api.openai.com/v1?key=x",
            "https://api.openai.com/v1#frag",
            "https:///v1",
            "https://",
            "https://api.openai.com/v1\n",
            "",
        ] {
            assert!(normalize_endpoint(bad).is_err(), "should reject {bad:?}");
        }
    }
}
