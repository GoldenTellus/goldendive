#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    Quota,
    Credits,
    Plan,
    Key,
    Model,
    Busy,
    Timeout,
    Local,
    Network,
    Error,
}

impl FailureKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Quota => "quota",
            Self::Credits => "credits",
            Self::Plan => "plan",
            Self::Key => "key",
            Self::Model => "model",
            Self::Busy => "busy",
            Self::Timeout => "timeout",
            Self::Local => "local",
            Self::Network => "network",
            Self::Error => "error",
        }
    }
}

/// Map HTTP status codes to provider failure kinds (retryable vs terminal).
pub fn classify_status(status: u16) -> FailureKind {
    match status {
        401 | 403 => FailureKind::Key,
        402 => FailureKind::Credits,
        404 => FailureKind::Model,
        408 => FailureKind::Timeout,
        409 => FailureKind::Busy,
        429 => FailureKind::Busy,
        500..=599 => FailureKind::Error,
        _ => FailureKind::Error,
    }
}

/// Map provider error text to a failure kind.
pub fn classify_message(message: &str) -> FailureKind {
    let m = message.to_ascii_lowercase();
    if m.contains("quota") || m.contains("rate limit") {
        FailureKind::Quota
    } else if m.contains("credit") || m.contains("insufficient balance") || m.contains("余额") {
        FailureKind::Credits
    } else if m.contains("plan") || m.contains("subscription") {
        FailureKind::Plan
    } else if m.contains("api key") || m.contains("unauthorized") || m.contains("invalid key") {
        FailureKind::Key
    } else if m.contains("model") && (m.contains("not found") || m.contains("unknown")) {
        FailureKind::Model
    } else if m.contains("busy")
        || m.contains("overloaded")
        || m.contains("429")
        || m.contains("529")
    {
        FailureKind::Busy
    } else if m.contains("timeout") || m.contains("timed out") {
        FailureKind::Timeout
    } else if m.contains("connection refused") || m.contains("localhost") || m.contains("127.0.0.1")
    {
        FailureKind::Local
    } else if m.contains("network") || m.contains("dns") || m.contains("connection reset") {
        FailureKind::Network
    } else {
        FailureKind::Error
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn classifies_status_and_messages() {
        assert_eq!(classify_status(401), FailureKind::Key);
        assert_eq!(classify_status(402), FailureKind::Credits);
        assert_eq!(classify_status(429), FailureKind::Busy);
        assert_eq!(classify_status(503), FailureKind::Error);
        assert_eq!(
            classify_message("Insufficient credits"),
            FailureKind::Credits
        );
        assert_eq!(
            classify_message("connection refused 127.0.0.1"),
            FailureKind::Local
        );
        assert_eq!(classify_message("timeout after 60s"), FailureKind::Timeout);
        assert_eq!(classify_message("overloaded"), FailureKind::Busy);
        assert_eq!(classify_message("something odd"), FailureKind::Error);
    }
}
