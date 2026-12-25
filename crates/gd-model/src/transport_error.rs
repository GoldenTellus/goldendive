use thiserror::Error;

use crate::egress::EgressError;
use crate::failure::{classify_message, classify_status, FailureKind};
use crate::sse::SseError;

#[derive(Debug, Error)]
pub enum TransportError {
    #[error("invalid url: {0}")]
    InvalidUrl(String),
    #[error("egress denied: {0}")]
    EgressDenied(String),
    #[error("invalid request: {0}")]
    InvalidRequest(String),
    #[error("http error: {0}")]
    Http(String),
    #[error("network error: {0}")]
    Network(String),
    #[error("http status {status}")]
    HttpStatus { status: u16 },
    #[error("stream error: {0}")]
    Stream(String),
    #[error("response too large")]
    TooLarge,
    #[error("websocket error: {0}")]
    WebSocket(String),
    #[error("timeout")]
    Timeout,
    #[error("cancelled")]
    Cancelled,
    #[error("missing secret {env}")]
    MissingSecret { env: String },
    #[error("invalid response: {0}")]
    InvalidResponse(String),
}

impl TransportError {
    pub fn failure_kind(&self) -> FailureKind {
        match self {
            TransportError::HttpStatus { status } => classify_status(*status),
            TransportError::TooLarge => FailureKind::Error,
            TransportError::Timeout => FailureKind::Timeout,
            TransportError::Network(_) => FailureKind::Network,
            TransportError::MissingSecret { .. } => FailureKind::Key,
            TransportError::Cancelled => FailureKind::Error,
            TransportError::EgressDenied(_) => FailureKind::Error,
            other => classify_message(&other.to_string()),
        }
    }

    pub fn retryable(&self) -> bool {
        match self {
            TransportError::HttpStatus { status } => {
                matches!(*status, 408 | 409 | 429 | 500..=599)
            }
            TransportError::Timeout | TransportError::Network(_) => true,
            _ => false,
        }
    }

    pub fn status(&self) -> Option<u16> {
        match self {
            TransportError::HttpStatus { status } => Some(*status),
            _ => None,
        }
    }
}

impl From<SseError> for TransportError {
    fn from(e: SseError) -> Self {
        TransportError::Stream(e.to_string())
    }
}

impl From<EgressError> for TransportError {
    fn from(e: EgressError) -> Self {
        TransportError::EgressDenied(e.to_string())
    }
}

pub(crate) fn map_reqwest(e: reqwest::Error) -> TransportError {
    let timeout = e.is_timeout();
    let network = e.is_connect() || e.is_request() || e.is_body();
    let safe = e.without_url().to_string();
    if timeout {
        TransportError::Timeout
    } else if network {
        TransportError::Network(safe)
    } else {
        TransportError::Http(safe)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_retryable_and_failure_kinds() {
        let busy = TransportError::HttpStatus { status: 429 };
        assert!(busy.retryable());
        assert_eq!(busy.failure_kind(), FailureKind::Busy);
        assert_eq!(busy.status(), Some(429));
        assert!(!TransportError::HttpStatus { status: 401 }.retryable());
        assert!(TransportError::Timeout.retryable());
        assert!(TransportError::Network("reset".into()).retryable());
        assert!(!TransportError::EgressDenied("denied".into()).retryable());
        assert_eq!(
            TransportError::MissingSecret {
                env: "OPENAI_API_KEY".into()
            }
            .failure_kind(),
            FailureKind::Key
        );
    }
}
