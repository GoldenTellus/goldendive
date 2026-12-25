//! MCP Streamable HTTP session lifecycle and per-session SSE event fan-out.
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde_json::{json, Value};

use crate::clock::{generate_session_id, Clock, SystemClock};
use crate::session_stream::SseSubscription;
pub use crate::session_types::{SessionConfig, SessionError, SessionInfo};
use crate::sse::SseEvent;

struct StoredEvent {
    id: u64,
    event: SseEvent,
}

struct Subscriber {
    id: u64,
    sender: SyncSender<SseEvent>,
}

struct Session {
    created_at: Instant,
    last_seen: Instant,
    expires_at: Instant,
    next_event_id: u64,
    events: VecDeque<StoredEvent>,
    subscribers: Vec<Subscriber>,
}

#[derive(Default)]
struct StoreInner {
    sessions: HashMap<String, Session>,
    next_sub_id: u64,
}

/// Shared, thread-safe session store and event bus.
#[derive(Clone)]
pub struct McpSessionStore {
    inner: Arc<Mutex<StoreInner>>,
    config: SessionConfig,
    clock: Arc<dyn Clock>,
}

impl fmt::Debug for McpSessionStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("McpSessionStore")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl McpSessionStore {
    pub fn new(config: SessionConfig) -> Self {
        Self::with_clock(config, Arc::new(SystemClock))
    }

    pub fn with_clock(config: SessionConfig, clock: Arc<dyn Clock>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(StoreInner::default())),
            config,
            clock,
        }
    }

    pub fn config(&self) -> &SessionConfig {
        &self.config
    }

    fn valid_id(&self, id: &str) -> bool {
        !id.is_empty()
            && id.len() <= self.config.max_id_len
            && id.bytes().all(|b| (0x21..=0x7e).contains(&b))
    }

    /// Create a new session id, or fail when the session table is full.
    pub fn create_session(&self) -> Result<String, SessionError> {
        let mut inner = self.inner.lock().expect("session lock");
        let now = self.clock.now();
        self.purge_locked(&mut inner, now);
        if inner.sessions.len() >= self.config.max_sessions {
            return Err(SessionError::Limit);
        }
        let mut id = generate_session_id();
        for _ in 0..8 {
            if !inner.sessions.contains_key(&id) {
                break;
            }
            id = generate_session_id();
        }
        inner.sessions.insert(
            id.clone(),
            Session {
                created_at: now,
                last_seen: now,
                expires_at: now + self.config.ttl,
                next_event_id: 1,
                events: VecDeque::new(),
                subscribers: Vec::new(),
            },
        );
        Ok(id)
    }

    /// Validate and touch a session. Expired sessions are removed (sliding TTL).
    pub fn validate(&self, id: &str) -> Result<SessionInfo, SessionError> {
        if !self.valid_id(id) {
            return Err(SessionError::NotFound);
        }
        let mut inner = self.inner.lock().expect("session lock");
        let now = self.clock.now();
        let Some(session) = inner.sessions.get_mut(id) else {
            return Err(SessionError::NotFound);
        };
        if now >= session.expires_at {
            inner.sessions.remove(id);
            return Err(SessionError::Expired);
        }
        session.last_seen = now;
        if self.config.sliding_expiry {
            session.expires_at = now + self.config.ttl;
        }
        Ok(info(id, session))
    }

    /// Terminate a session (closing any open SSE streams). Reuse then returns 404.
    pub fn delete_session(&self, id: &str) -> Result<(), SessionError> {
        if !self.valid_id(id) {
            return Err(SessionError::NotFound);
        }
        let mut inner = self.inner.lock().expect("session lock");
        let now = self.clock.now();
        let Some(session) = inner.sessions.get(id) else {
            return Err(SessionError::NotFound);
        };
        let expired = now >= session.expires_at;
        inner.sessions.remove(id);
        if expired {
            Err(SessionError::Expired)
        } else {
            Ok(())
        }
    }

    pub fn sweep_expired(&self) -> usize {
        let mut inner = self.inner.lock().expect("session lock");
        let now = self.clock.now();
        self.purge_locked(&mut inner, now)
    }

    pub fn session_count(&self) -> usize {
        let mut inner = self.inner.lock().expect("session lock");
        let now = self.clock.now();
        self.purge_locked(&mut inner, now);
        inner.sessions.len()
    }

    pub fn subscriber_count(&self, id: &str) -> usize {
        let inner = self.inner.lock().expect("session lock");
        inner
            .sessions
            .get(id)
            .map(|session| session.subscribers.len())
            .unwrap_or(0)
    }

    /// Publish a JSON-RPC notification to one session, or broadcast to all when `None`.
    /// Returns the number of sessions that received it.
    pub fn publish_notification(
        &self,
        session_id: Option<&str>,
        method: &str,
        params: Option<Value>,
    ) -> Result<usize, SessionError> {
        let mut message = json!({"jsonrpc": "2.0", "method": method});
        if let Some(params) = params.filter(|params| !params.is_null()) {
            message["params"] = params;
        }
        let data = serde_json::to_string(&message).unwrap_or_else(|_| "{}".into());
        let mut inner = self.inner.lock().expect("session lock");
        let now = self.clock.now();
        self.purge_locked(&mut inner, now);
        if let Some(id) = session_id {
            if !self.valid_id(id) {
                return Err(SessionError::NotFound);
            }
            let Some(session) = inner.sessions.get_mut(id) else {
                return Err(SessionError::NotFound);
            };
            self.append_event(session, data);
            return Ok(1);
        }
        let count = inner.sessions.len();
        for session in inner.sessions.values_mut() {
            self.append_event(session, data.clone());
        }
        Ok(count)
    }

    fn append_event(&self, session: &mut Session, data: String) {
        let event_id = session.next_event_id;
        session.next_event_id = session.next_event_id.saturating_add(1);
        let event = SseEvent::message(Some(event_id), data);
        session.events.push_back(StoredEvent {
            id: event_id,
            event: event.clone(),
        });
        while session.events.len() > self.config.event_log_capacity.max(1) {
            session.events.pop_front();
        }
        session.subscribers.retain(|sub| {
            !matches!(
                sub.sender.try_send(event.clone()),
                Err(TrySendError::Full(_) | TrySendError::Disconnected(_))
            )
        });
    }

    /// Subscribe to future (and optionally replayed) events for one session.
    pub fn subscribe(
        &self,
        id: &str,
        last_event_id: Option<u64>,
    ) -> Result<SseSubscription, SessionError> {
        if !self.valid_id(id) {
            return Err(SessionError::NotFound);
        }
        let mut inner = self.inner.lock().expect("session lock");
        let now = self.clock.now();
        self.purge_locked(&mut inner, now);
        if !inner.sessions.contains_key(id) {
            return Err(SessionError::NotFound);
        }
        let sub_id = {
            inner.next_sub_id = inner.next_sub_id.wrapping_add(1);
            inner.next_sub_id
        };
        let session = inner.sessions.get_mut(id).expect("checked above");
        if session.subscribers.len() >= self.config.max_streams_per_session {
            return Err(SessionError::TooManyStreams);
        }
        let capacity = self
            .config
            .stream_buffer
            .max(self.config.event_log_capacity)
            .max(1);
        let (sender, receiver) = mpsc::sync_channel(capacity);
        if let Some(last) = last_event_id {
            for stored in session.events.iter().filter(|stored| stored.id > last) {
                if sender.try_send(stored.event.clone()).is_err() {
                    return Err(SessionError::TooManyStreams);
                }
            }
        }
        session.subscribers.push(Subscriber { id: sub_id, sender });
        Ok(SseSubscription::new(
            receiver,
            id.to_string(),
            sub_id,
            self.clone(),
        ))
    }

    pub(crate) fn unsubscribe(&self, session_id: &str, sub_id: u64) {
        let mut inner = self.inner.lock().expect("session lock");
        if let Some(session) = inner.sessions.get_mut(session_id) {
            session.subscribers.retain(|sub| sub.id != sub_id);
        }
    }

    fn purge_locked(&self, inner: &mut StoreInner, now: Instant) -> usize {
        let before = inner.sessions.len();
        inner.sessions.retain(|_, session| now < session.expires_at);
        before - inner.sessions.len()
    }
}

fn info(id: &str, session: &Session) -> SessionInfo {
    SessionInfo {
        id: id.to_string(),
        created_at: session.created_at,
        last_seen: session.last_seen,
        expires_at: session.expires_at,
        next_event_id: session.next_event_id,
        subscribers: session.subscribers.len(),
        buffered_events: session.events.len(),
    }
}
