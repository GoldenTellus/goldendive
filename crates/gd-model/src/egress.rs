//! Outbound provider host allowlist (scope A-03/B-06).
//!
//! Provider clients always pass the URL through this policy before any request.
//! Non-loopback hosts require HTTPS/WSS; HTTP/WS is allowed only for loopback when
//! the explicit test flag is enabled. Redirects are disabled by the transport so
//! an allowlisted host cannot bounce traffic to an unapproved one.

use std::collections::BTreeSet;
use std::fmt;
use std::net::IpAddr;

use reqwest::Url;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EgressError {
    Denied {
        provider: Option<String>,
        host: String,
        reason: String,
    },
}

impl EgressError {
    pub fn code(&self) -> &'static str {
        "egress_denied"
    }
}

impl fmt::Display for EgressError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Denied {
                provider,
                host,
                reason,
            } => {
                let who = provider.as_deref().unwrap_or("direct");
                write!(f, "egress denied for {who} at {host}: {reason}")
            }
        }
    }
}

impl std::error::Error for EgressError {}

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

/// Hosts implicitly approved for each built-in provider when that provider is enabled.
pub fn default_hosts_for_provider(provider: &str) -> &'static [&'static str] {
    match provider.to_ascii_lowercase().as_str() {
        "openai" => &["api.openai.com"],
        "qwen" | "dashscope" => &["dashscope.aliyuncs.com", "dashscope-intl.aliyuncs.com"],
        "anthropic" => &["api.anthropic.com"],
        "gemini" => &["generativelanguage.googleapis.com"],
        _ => &[],
    }
}

#[derive(Debug, Clone, Default)]
pub struct EgressPolicy {
    allowed_providers: BTreeSet<String>,
    allowed_hosts: BTreeSet<String>,
    allow_loopback_for_tests: bool,
}

impl EgressPolicy {
    pub fn strict() -> Self {
        Self::default()
    }

    pub fn new(
        allowed_providers: impl IntoIterator<Item = impl Into<String>>,
        allowed_hosts: impl IntoIterator<Item = impl Into<String>>,
        allow_loopback_for_tests: bool,
    ) -> Self {
        Self {
            allowed_providers: allowed_providers
                .into_iter()
                .map(|p| p.into().to_ascii_lowercase())
                .collect(),
            allowed_hosts: allowed_hosts
                .into_iter()
                .map(|h| normalize_host(&h.into()))
                .collect(),
            allow_loopback_for_tests,
        }
    }

    pub fn for_provider(provider: impl Into<String>) -> Self {
        Self::strict().with_provider(provider)
    }

    /// Explicit local test policy: allows only loopback HTTP/WS/HTTPS/WSS hosts.
    pub fn for_local_tests() -> Self {
        Self {
            allow_loopback_for_tests: true,
            ..Self::default()
        }
    }

    pub fn with_provider(mut self, provider: impl Into<String>) -> Self {
        self.allowed_providers
            .insert(provider.into().to_ascii_lowercase());
        self
    }

    pub fn with_host(mut self, host: impl Into<String>) -> Self {
        self.allowed_hosts.insert(normalize_host(&host.into()));
        self
    }

    pub fn with_loopback_for_tests(mut self) -> Self {
        self.allow_loopback_for_tests = true;
        self
    }

    pub fn authorize_http(&self, provider: Option<&str>, url: &Url) -> Result<(), EgressError> {
        self.authorize(provider, url, "https", "http", "HTTPS")
    }

    pub fn authorize_ws(&self, provider: Option<&str>, url: &Url) -> Result<(), EgressError> {
        self.authorize(provider, url, "wss", "ws", "WSS")
    }

    fn authorize(
        &self,
        provider: Option<&str>,
        url: &Url,
        secure_scheme: &str,
        insecure_scheme: &str,
        secure_label: &str,
    ) -> Result<(), EgressError> {
        let host = url
            .host_str()
            .ok_or_else(|| self.deny(provider, "", "URL has no host"))?
            .to_string();
        let host_norm = normalize_host(&host);
        if !url.username().is_empty() || url.password().is_some() {
            return Err(self.deny(provider, &host_norm, "URL userinfo is not allowed"));
        }
        let scheme = url.scheme().to_ascii_lowercase();
        if scheme == insecure_scheme {
            if self.allow_loopback_for_tests && is_loopback_host(&host_norm) {
                return Ok(());
            }
            return Err(self.deny(
                provider,
                &host_norm,
                &format!("plaintext {insecure_scheme} is allowed only for explicit loopback tests"),
            ));
        }
        if scheme != secure_scheme {
            return Err(self.deny(
                provider,
                &host_norm,
                &format!("scheme must be {secure_label}"),
            ));
        }
        if self.allow_loopback_for_tests && is_loopback_host(&host_norm) {
            return Ok(());
        }
        if let Some(provider) = provider {
            let key = provider.to_ascii_lowercase();
            if !self.allowed_providers.contains(&key) {
                return Err(self.deny(
                    Some(provider),
                    &host_norm,
                    "provider is not in the allowed list (no fallback)",
                ));
            }
        }
        let default_host = provider.is_some_and(|p| {
            default_hosts_for_provider(p)
                .iter()
                .any(|h| normalize_host(h) == host_norm)
        });
        if !self.allowed_hosts.contains(&host_norm) && !default_host {
            return Err(self.deny(
                provider,
                &host_norm,
                "host is not in the allowed list (no fallback)",
            ));
        }
        Ok(())
    }

    fn deny(&self, provider: Option<&str>, host: &str, reason: &str) -> EgressError {
        EgressError::Denied {
            provider: provider.map(str::to_string),
            host: host.to_string(),
            reason: reason.to_string(),
        }
    }
}
