//! One open per-session SSE subscription; dropping it cancels the stream.
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use crate::session::McpSessionStore;
use crate::sse::SseEvent;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamRecv {
    Event(SseEvent),
    Timeout,
    Closed,
}

/// One open SSE subscription; dropping it cancels the stream and unregisters.
#[derive(Debug)]
pub struct SseSubscription {
    receiver: Receiver<SseEvent>,
    session_id: String,
    sub_id: u64,
    store: McpSessionStore,
}

impl SseSubscription {
    pub(crate) fn new(
        receiver: Receiver<SseEvent>,
        session_id: String,
        sub_id: u64,
        store: McpSessionStore,
    ) -> Self {
        Self {
            receiver,
            session_id,
            sub_id,
            store,
        }
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn recv_timeout(&self, timeout: Duration) -> StreamRecv {
        match self.receiver.recv_timeout(timeout) {
            Ok(event) => StreamRecv::Event(event),
            Err(RecvTimeoutError::Timeout) => StreamRecv::Timeout,
            Err(RecvTimeoutError::Disconnected) => StreamRecv::Closed,
        }
    }
}

impl Drop for SseSubscription {
    fn drop(&mut self) {
        self.store.unsubscribe(&self.session_id, self.sub_id);
    }
}
