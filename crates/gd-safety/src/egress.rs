//! Outbound provider/decider allowlist (scope A-03/B-06).
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    pub name: String,
    pub is_mcp: bool,
    pub is_loopback: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EgressDeny {
    pub code: &'static str,
    pub reason: String,
}

#[derive(Debug, Clone, Default)]
pub struct EgressPolicy {
    allowed_providers: BTreeSet<String>,
    allowed_deciders: BTreeSet<String>,
    loopback_exception: bool,
    cwd_config_trusted: bool,
}

impl EgressPolicy {
    pub fn new(
        allowed_providers: impl IntoIterator<Item = impl Into<String>>,
        allowed_deciders: impl IntoIterator<Item = impl Into<String>>,
        loopback_exception: bool,
        cwd_config_trusted: bool,
    ) -> Self {
        Self {
            allowed_providers: allowed_providers.into_iter().map(Into::into).collect(),
            allowed_deciders: allowed_deciders.into_iter().map(Into::into).collect(),
            loopback_exception,
            cwd_config_trusted,
        }
    }

    pub fn authorize_provider(&self, provider: &str, caller: &Caller) -> Result<(), EgressDeny> {
        self.authorize(
            self.allowed_providers.contains(provider),
            provider,
            caller,
            "provider",
        )
    }

    pub fn authorize_decider(&self, decider: &str, caller: &Caller) -> Result<(), EgressDeny> {
        self.authorize(
            self.allowed_deciders.contains(decider),
            decider,
            caller,
            "decider",
        )
    }

    fn authorize(
        &self,
        allowed: bool,
        resource: &str,
        caller: &Caller,
        kind: &str,
    ) -> Result<(), EgressDeny> {
        if allowed {
            return Ok(());
        }
        if caller.is_loopback && self.loopback_exception {
            return Ok(());
        }
        let suffix = if caller.is_mcp {
            " (MCP caller, no fallback)"
        } else {
            " (no fallback)"
        };
        Err(EgressDeny {
            code: "egress_denied",
            reason: format!("{kind} '{resource}' is not in the allowed list{suffix}"),
        })
    }

    pub fn cwd_config_trusted(&self) -> bool {
        self.cwd_config_trusted
    }
}

/// CWD TOML is untrusted by default and must not widen the allowlist.
pub fn config_from_cwd_is_untrusted() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mcp_caller(loopback: bool) -> Caller {
        Caller {
            name: "mcp:test".into(),
            is_mcp: true,
            is_loopback: loopback,
        }
    }

    #[test]
    fn unlisted_provider_denied_without_fallback() {
        let p = EgressPolicy::new(["openai"], ["local"], false, false);
        assert!(p.authorize_provider("openai", &mcp_caller(false)).is_ok());
        let err = p
            .authorize_provider("raixis:hosted", &mcp_caller(false))
            .unwrap_err();
        assert_eq!(err.code, "egress_denied");
        assert!(err.reason.contains("no fallback"));
    }

    #[test]
    fn loopback_exception_still_requires_flag() {
        let strict = EgressPolicy::new(["openai"], [] as [&str; 0], false, false);
        assert!(strict
            .authorize_provider("ollama", &mcp_caller(true))
            .is_err());
        let local = EgressPolicy::new(["openai"], [] as [&str; 0], true, false);
        assert!(local
            .authorize_provider("ollama", &mcp_caller(true))
            .is_ok());
    }

    #[test]
    fn deciders_are_checked_too() {
        let p = EgressPolicy::new([] as [&str; 0], ["local"], false, false);
        assert!(p.authorize_decider("local", &mcp_caller(false)).is_ok());
        assert!(p.authorize_decider("jev", &mcp_caller(false)).is_err());
        assert!(config_from_cwd_is_untrusted());
    }
}
