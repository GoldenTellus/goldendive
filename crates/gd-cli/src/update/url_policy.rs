//! Update URL egress, credential, path-safety and redirect whitelist rules.
#![forbid(unsafe_code)]

use crate::CliError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlOrigin {
    pub scheme: String,
    pub host: String,
    pub port: Option<u16>,
}

/// Validate an update manifest or artifact URL (https, or loopback http).
pub fn validate_update_url(raw: &str) -> Result<(), CliError> {
    origin_from_str(raw).map(|_| ()).ok_or_else(|| {
        CliError::InvalidArgs(
            "update URL must be https:// (or a loopback http origin) with no credentials, \
             fragments, or traversal segments"
                .into(),
        )
    })
}

/// Parse and validate a URL string into its scheme/host/port origin.
pub fn origin_from_str(raw: &str) -> Option<UrlOrigin> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 || trimmed != raw {
        return None;
    }
    if trimmed
        .bytes()
        .any(|b| b <= 0x20 || b == 0x7f || b == b'\\' || b == b'#')
    {
        return None;
    }
    // Check the raw path before URL normalization can collapse `..` segments.
    let after_scheme = trimmed.split_once("://")?.1;
    if let Some(start) = after_scheme.find('/') {
        let rest = &after_scheme[start..];
        let path = rest.split('?').next().unwrap_or(rest);
        if !path_is_safe(path) {
            return None;
        }
    }
    let url = reqwest::Url::parse(trimmed).ok()?;
    origin_checked(&url)
}

/// Origin of an already-parsed URL (used by the redirect policy).
pub fn origin_from_url(url: &reqwest::Url) -> Option<UrlOrigin> {
    origin_checked(url)
}

fn origin_checked(url: &reqwest::Url) -> Option<UrlOrigin> {
    if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
        return None;
    }
    let scheme = url.scheme().to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let host = url
        .host_str()?
        .trim_matches(['[', ']'])
        .to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    let loopback = matches!(host.as_str(), "localhost" | "127.0.0.1" | "::1");
    if scheme == "http" && !loopback {
        return None;
    }
    if !path_is_safe(url.path()) {
        return None;
    }
    Some(UrlOrigin {
        scheme,
        host,
        port: url.port(),
    })
}

fn path_is_safe(path: &str) -> bool {
    if path.contains('\\') {
        return false;
    }
    for segment in path.split('/') {
        let lower = segment.to_ascii_lowercase();
        if segment == "." || segment == ".." {
            return false;
        }
        if lower.contains("%2e") || lower.contains("%2f") || lower.contains("%5c") {
            return false;
        }
    }
    true
}

/// Redirects must stay on the exact same scheme, host, and port.
pub fn same_origin(allowed: &UrlOrigin, candidate: &reqwest::Url) -> bool {
    origin_from_url(candidate).as_ref() == Some(allowed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn egress_requires_https_or_loopback_http_without_credentials() {
        for ok in [
            "https://updates.example/release/manifest.json",
            "https://updates.example:8443/a.tar",
            "http://127.0.0.1:8080/manifest.json",
            "http://localhost:9/a.tar",
            "http://[::1]:9/a.tar",
        ] {
            assert!(validate_update_url(ok).is_ok(), "{ok}");
        }
        for bad in [
            "http://evil.example/manifest.json",
            "http://127.0.0.1.evil.example/m",
            "https://user:pass@updates.example/m",
            "https://updates.example/m#frag",
            "https://updates.example/../secret",
            "https://updates.example/%2e%2e/secret",
            "https://updates.example/a%2fb",
            "file:///tmp/manifest.json",
            "ftp://updates.example/m",
            "",
        ] {
            assert!(validate_update_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn redirect_whitelist_requires_same_origin() {
        let base = origin_from_str("https://updates.example/a.tar").unwrap();
        let ok = reqwest::Url::parse("https://updates.example:443/other.tar").unwrap();
        assert!(same_origin(&base, &ok));
        for bad in [
            "http://updates.example/a.tar",
            "https://updates.example:8443/a.tar",
            "https://cdn.example/a.tar",
        ] {
            let url = reqwest::Url::parse(bad).unwrap();
            assert!(!same_origin(&base, &url), "{bad}");
        }
    }
}
