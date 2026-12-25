//! `Origin` validation for browser-facing loopback HTTP endpoints.

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum OriginPolicy {
    /// Absent Origin is allowed (non-browser clients); present Origin must be loopback.
    #[default]
    LoopbackOnly,
    /// Only the exact listed origins (plus absent Origin) are allowed.
    AllowListed(Vec<String>),
    /// Every request carrying an Origin header is refused.
    RejectAll,
}

impl OriginPolicy {
    pub fn allows(&self, origin: Option<&str>) -> bool {
        let Some(origin) = origin else {
            return true;
        };
        match self {
            Self::RejectAll => false,
            Self::LoopbackOnly => is_loopback_origin(origin),
            Self::AllowListed(list) => {
                is_loopback_origin(origin)
                    || list
                        .iter()
                        .any(|allowed| allowed.eq_ignore_ascii_case(origin.trim()))
            }
        }
    }
}

/// Parse `scheme://host[:port]` and require a loopback host (no path/userinfo/fragment).
pub fn is_loopback_origin(origin: &str) -> bool {
    let origin = origin.trim();
    let Some((scheme, rest)) = origin.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    if rest.is_empty()
        || rest
            .bytes()
            .any(|b| b <= 0x20 || b >= 0x7f || matches!(b, b'/' | b'?' | b'#' | b'@' | b'\\'))
    {
        return false;
    }
    let host = if let Some(after_bracket) = rest.strip_prefix('[') {
        let Some(pos) = after_bracket.find(']') else {
            return false;
        };
        let host = &after_bracket[..pos];
        let port = &after_bracket[pos + 1..];
        if !port.is_empty() && !valid_port(port.strip_prefix(':').unwrap_or("")) {
            return false;
        }
        host
    } else {
        match rest.rsplit_once(':') {
            Some((host, port)) => {
                if !valid_port(port) {
                    return false;
                }
                host
            }
            None => rest,
        }
    };
    matches!(
        host.to_ascii_lowercase().as_str(),
        "localhost" | "127.0.0.1" | "::1"
    )
}

fn valid_port(port: &str) -> bool {
    !port.is_empty()
        && port.len() <= 5
        && port.bytes().all(|b| b.is_ascii_digit())
        && port.parse::<u16>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_origins_allowed_others_rejected() {
        let policy = OriginPolicy::LoopbackOnly;
        assert!(policy.allows(None));
        for ok in [
            "http://localhost",
            "http://localhost:3000",
            "https://127.0.0.1:8443",
            "http://[::1]:5173",
        ] {
            assert!(policy.allows(Some(ok)), "{ok}");
        }
        for bad in [
            "null",
            "http://evil.example",
            "http://localhost.evil.example",
            "http://127.0.0.1.evil.example",
            "http://localhost/path",
            "http://user@localhost",
            "ws://localhost",
            "http://localhost:bad",
            "http://[::1",
            "javascript:alert(1)",
        ] {
            assert!(!policy.allows(Some(bad)), "{bad}");
        }
    }

    #[test]
    fn allow_listed_and_reject_all() {
        let listed = OriginPolicy::AllowListed(vec!["https://app.example".into()]);
        assert!(listed.allows(Some("https://app.example")));
        assert!(listed.allows(Some("http://localhost:1234")));
        assert!(!listed.allows(Some("https://other.example")));
        assert!(!OriginPolicy::RejectAll.allows(Some("http://localhost")));
        assert!(OriginPolicy::RejectAll.allows(None));
    }
}
