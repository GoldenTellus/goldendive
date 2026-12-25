//! Session configuration, error and snapshot types.
use std::fmt;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub ttl: Duration,
    pub sliding_expiry: bool,
    pub max_sessions: usize,
    pub max_id_len: usize,
    pub event_log_capacity: usize,
    pub stream_buffer: usize,
    pub max_streams_per_session: usize,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            ttl: Duration::from_secs(30 * 60),
            sliding_expiry: true,
            max_sessions: 256,
            max_id_len: 128,
            event_log_capacity: 256,
            stream_buffer: 256,
            max_streams_per_session: 4,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionError {
    NotFound,
    Expired,
    Limit,
    TooManyStreams,
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(f, "unknown session"),
            Self::Expired => write!(f, "session expired"),
            Self::Limit => write!(f, "session limit reached"),
            Self::TooManyStreams => write!(f, "too many event streams for session"),
        }
    }
}

impl std::error::Error for SessionError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionInfo {
    pub id: String,
    pub created_at: Instant,
    pub last_seen: Instant,
    pub expires_at: Instant,
    pub next_event_id: u64,
    pub subscribers: usize,
    pub buffered_events: usize,
}
