//! Endpoint egress validation and OpenAI-compatible URL normalization.

use std::net::IpAddr;

use reqwest::Url;

use crate::VisionError;

/// Validate a provider endpoint: http(s) only, HTTPS except loopback HTTP, no
/// credentials in the URL, non-empty host, and no whitespace/control chars.
pub(crate) fn validate_endpoint(endpoint: &str) -> Result<Url, VisionError> {
    if endpoint.is_empty() {
        return Err(VisionError::new("invalid_endpoint", "endpoint is empty"));
    }
    if endpoint
        .chars()
        .any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(VisionError::new(
            "invalid_endpoint",
            "endpoint contains control or whitespace characters",
        ));
    }
    let url = Url::parse(endpoint).map_err(|_| {
        VisionError::new("invalid_endpoint", "endpoint is not a valid absolute URL")
    })?;
    let scheme = url.scheme();
    if scheme != "http" && scheme != "https" {
        return Err(VisionError::new(
            "invalid_endpoint",
            "endpoint scheme must be http or https",
        ));
    }
    if let Some((prefix, rest)) = endpoint.split_once("://") {
        if prefix.eq_ignore_ascii_case(scheme) && (rest.is_empty() || rest.starts_with('/')) {
            return Err(VisionError::new("invalid_endpoint", "endpoint has no host"));
        }
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(VisionError::new(
            "invalid_endpoint",
            "endpoint must not contain URL credentials",
        ));
    }
    let host = url
        .host_str()
        .filter(|host| !host.is_empty())
        .ok_or_else(|| VisionError::new("invalid_endpoint", "endpoint has no host"))?;
    if scheme == "http" && !is_loopback_host(host) {
        return Err(VisionError::new(
            "invalid_endpoint",
            "plain http is allowed only for loopback endpoints",
        ));
    }
    Ok(url)
}

fn is_loopback_host(host: &str) -> bool {
    let host = host.trim_end_matches('.');
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    bare.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Accept either a base URL (`https://api.openai.com/v1`) or a full
/// `/chat/completions` URL, normalizing trailing slashes.
pub(crate) fn openai_chat_url(endpoint: &str) -> Result<Url, VisionError> {
    let mut url = validate_endpoint(endpoint)?;
    let path = url.path().trim_end_matches('/');
    let normalized = if path.ends_with("/chat/completions") {
        path.to_string()
    } else {
        format!("{path}/chat/completions")
    };
    url.set_path(&normalized);
    url.set_fragment(None);
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_https_and_loopback_http_and_rejects_insecure_urls() {
        assert!(validate_endpoint("https://api.openai.com/v1").is_ok());
        assert!(validate_endpoint("http://127.0.0.1:8080/v1").is_ok());
        assert!(validate_endpoint("http://localhost:8080/v1").is_ok());
        assert!(validate_endpoint("http://[::1]:8080/v1").is_ok());
        for bad in [
            "http://example.com/v1",
            "ftp://example.com/v1",
            "https://user:pass@example.com/v1",
            "https://user@example.com/v1",
            "https://",
            "https:///chat",
            "",
            "https://example.com/v1\n",
            "https://example.com/v1 ",
            "http://localhost.evil.example/v1",
        ] {
            let err = validate_endpoint(bad).unwrap_err();
            assert_eq!(err.code, "invalid_endpoint", "input: {bad:?}");
        }
    }

    #[test]
    fn normalizes_openai_base_and_full_endpoints() {
        let base = openai_chat_url("https://api.openai.com/v1").unwrap();
        assert_eq!(base.as_str(), "https://api.openai.com/v1/chat/completions");
        let slash = openai_chat_url("https://api.openai.com/v1/").unwrap();
        assert_eq!(slash.as_str(), "https://api.openai.com/v1/chat/completions");
        let full = openai_chat_url("https://api.openai.com/v1/chat/completions").unwrap();
        assert_eq!(full.as_str(), "https://api.openai.com/v1/chat/completions");
        let full_slash = openai_chat_url("http://127.0.0.1:9/v1/chat/completions/").unwrap();
        assert_eq!(
            full_slash.as_str(),
            "http://127.0.0.1:9/v1/chat/completions"
        );
        let root = openai_chat_url("http://localhost:9").unwrap();
        assert_eq!(root.as_str(), "http://localhost:9/chat/completions");
    }
}
