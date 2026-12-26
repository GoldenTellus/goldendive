//! Bounded in-memory agent task event log and SSE subscriptions for
//! `GET /agent/events` (Last-Event-ID replay + optional `run_id` filter).
//!
//! Events contain only task snapshots already returned by `/agent/task`
//! (no prompts, API keys or raw tool arguments). The log is memory-only and
//! bounded; clients that fall behind receive only the retained window.

use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use crate::control_plane::ControlError;
use crate::endpoint_stream::{HttpStream, StreamSource};
use crate::http::{accept_sse_ok, header_value};
use crate::session_stream::StreamRecv;
use crate::sse::{parse_last_event_id, SseEvent};

pub const AGENT_EVENTS_PATH: &str = "/agent/events";
pub const AGENT_EVENTS_PROTOCOL: &str = "goldendive.agent-events.v1";
pub const MAX_AGENT_EVENTS: usize = 100;
pub const MAX_AGENT_EVENT_SUBSCRIBERS: usize = 16;
const MAX_RUN_ID_LEN: usize = 128;

#[derive(Debug, Clone)]
struct StoredEvent {
    seq: u64,
    task_id: String,
    kind: String,
    data: Value,
}

struct Subscriber {
    id: u64,
    task_filter: Option<String>,
    sender: SyncSender<SseEvent>,
}

#[derive(Default)]
struct BrokerState {
    next_seq: u64,
    next_sub: u64,
    events: VecDeque<StoredEvent>,
    subscribers: Vec<Subscriber>,
}

/// Shared agent event broker. Cheap to clone; all clones share one bounded log
/// and subscriber set.
#[derive(Clone, Default)]
pub struct AgentEventBroker {
    inner: Arc<Mutex<BrokerState>>,
}

/// One open `/agent/events` SSE subscription. Dropping it unregisters the subscriber.
pub struct AgentEventSubscription {
    receiver: Receiver<SseEvent>,
    sub_id: u64,
    broker: AgentEventBroker,
}

impl AgentEventSubscription {
    pub fn recv_timeout(&self, timeout: Duration) -> StreamRecv {
        match self.receiver.recv_timeout(timeout) {
            Ok(event) => StreamRecv::Event(event),
            Err(mpsc::RecvTimeoutError::Timeout) => StreamRecv::Timeout,
            Err(mpsc::RecvTimeoutError::Disconnected) => StreamRecv::Closed,
        }
    }
}

impl Drop for AgentEventSubscription {
    fn drop(&mut self) {
        self.broker.unsubscribe(self.sub_id);
    }
}

fn envelope(event: &StoredEvent) -> Value {
    json!({
        "protocol": AGENT_EVENTS_PROTOCOL,
        "event": event.kind,
        "seq": event.seq,
        "task_id": event.task_id,
        "run_id": event.task_id,
        "data": event.data,
    })
}

fn sse_event(event: &StoredEvent) -> SseEvent {
    SseEvent {
        id: Some(event.seq.to_string()),
        event: event.kind.clone(),
        data: envelope(event).to_string(),
        retry: None,
    }
}

fn sse_headers() -> Vec<(String, String)> {
    vec![
        ("Content-Type".into(), "text/event-stream".into()),
        ("Cache-Control".into(), "no-cache".into()),
        ("Connection".into(), "keep-alive".into()),
        ("X-Content-Type-Options".into(), "nosniff".into()),
    ]
}

impl AgentEventBroker {
    /// Publish one task event. Returns the assigned monotonic sequence id.
    pub fn publish(&self, task_id: &str, kind: &str, data: Value) -> Option<u64> {
        let mut state = self.inner.lock().ok()?;
        state.next_seq = state.next_seq.saturating_add(1);
        let seq = state.next_seq;
        let stored = StoredEvent {
            seq,
            task_id: task_id.to_string(),
            kind: kind.to_string(),
            data,
        };
        if state.events.len() >= MAX_AGENT_EVENTS {
            state.events.pop_front();
        }
        state.events.push_back(stored.clone());
        let event = sse_event(&stored);
        state.subscribers.retain(|subscriber| {
            if subscriber
                .task_filter
                .as_deref()
                .is_some_and(|filter| filter != stored.task_id)
            {
                return true;
            }
            subscriber.sender.try_send(event.clone()).is_ok()
        });
        Some(seq)
    }

    /// Subscribe with optional task filter and replay after `last_event_id`.
    pub fn subscribe(
        &self,
        task_filter: Option<&str>,
        last_event_id: Option<u64>,
    ) -> Result<AgentEventSubscription, ControlError> {
        let mut state = self
            .inner
            .lock()
            .map_err(|_| ControlError::internal("agent event broker lock is poisoned"))?;
        if state.subscribers.len() >= MAX_AGENT_EVENT_SUBSCRIBERS {
            return Err(ControlError::new(
                429,
                "agent_events_limit",
                "too many open agent event streams",
            ));
        }
        let (sender, receiver) = mpsc::sync_channel(MAX_AGENT_EVENTS);
        let replay: Vec<SseEvent> = state
            .events
            .iter()
            .filter(|event| task_filter.is_none_or(|filter| event.task_id == filter))
            .filter(|event| last_event_id.is_none_or(|last| event.seq > last))
            .map(sse_event)
            .collect();
        for event in replay {
            sender.try_send(event).map_err(|_| {
                ControlError::new(
                    429,
                    "agent_events_limit",
                    "agent event replay buffer is full",
                )
            })?;
        }
        state.next_sub = state.next_sub.saturating_add(1);
        let sub_id = state.next_sub;
        state.subscribers.push(Subscriber {
            id: sub_id,
            task_filter: task_filter.map(str::to_string),
            sender,
        });
        Ok(AgentEventSubscription {
            receiver,
            sub_id,
            broker: self.clone(),
        })
    }

    fn unsubscribe(&self, sub_id: u64) {
        if let Ok(mut state) = self.inner.lock() {
            state
                .subscribers
                .retain(|subscriber| subscriber.id != sub_id);
        }
    }

    /// Build the SSE stream for `GET /agent/events` (auth/origin already checked).
    pub fn handle_sse(
        &self,
        headers: &[(String, String)],
        query: Option<&str>,
        keep_alive: Duration,
    ) -> Result<HttpStream, ControlError> {
        if !accept_sse_ok(headers) {
            return Err(ControlError::new(
                406,
                "sse_required",
                "GET /agent/events requires Accept: text/event-stream",
            ));
        }
        let task_filter = parse_run_id(query)?;
        let last = parse_last_event_id(header_value(headers, "last-event-id"));
        let subscription = self.subscribe(task_filter.as_deref(), last)?;
        Ok(HttpStream {
            headers: sse_headers(),
            source: StreamSource::AgentEvents(subscription),
            keep_alive,
        })
    }

    /// Read retained events (for tests/diagnostics), oldest first.
    pub fn snapshot(&self) -> Vec<Value> {
        self.inner
            .lock()
            .map(|state| state.events.iter().map(envelope).collect())
            .unwrap_or_default()
    }
}

fn parse_run_id(query: Option<&str>) -> Result<Option<String>, ControlError> {
    let parsed = crate::channel::query::parse_query(query)
        .map_err(|error| ControlError::invalid(error.message))?;
    let mut run_id = None;
    for (key, value) in parsed {
        if key != "run_id" {
            return Err(ControlError::invalid(format!(
                "{}: unknown query field",
                sanitize_label(&key)
            )));
        }
        if value.is_empty()
            || value.chars().count() > MAX_RUN_ID_LEN
            || value.chars().any(char::is_control)
        {
            return Err(ControlError::invalid("run_id: invalid value"));
        }
        run_id = Some(value);
    }
    Ok(run_id)
}

fn sanitize_label(value: &str) -> String {
    value
        .chars()
        .filter(|ch| !ch.is_control())
        .take(32)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recv_event(subscription: &AgentEventSubscription) -> SseEvent {
        match subscription.recv_timeout(Duration::from_millis(200)) {
            StreamRecv::Event(event) => event,
            StreamRecv::Timeout => panic!("expected event, got timeout"),
            StreamRecv::Closed => panic!("expected event, stream closed"),
        }
    }

    #[test]
    fn publish_assigns_ids_and_replays_after_last_event_id_with_filter() {
        let broker = AgentEventBroker::default();
        assert_eq!(
            broker.publish("task-1", "task.started", json!({"status": "running"})),
            Some(1)
        );
        assert_eq!(
            broker.publish("task-2", "task.started", json!({"status": "running"})),
            Some(2)
        );
        assert_eq!(
            broker.publish("task-1", "task.approved", json!({"status": "done"})),
            Some(3)
        );

        let replay = broker.subscribe(Some("task-1"), Some(1)).unwrap();
        let first = recv_event(&replay);
        assert_eq!(first.id.as_deref(), Some("3"));
        assert_eq!(first.event, "task.approved");
        let data: Value = serde_json::from_str(&first.data).unwrap();
        assert_eq!(data["protocol"], AGENT_EVENTS_PROTOCOL);
        assert_eq!(data["task_id"], "task-1");
        assert_eq!(data["run_id"], "task-1");

        let all = broker.subscribe(None, None).unwrap();
        let events: Vec<SseEvent> = (0..3).map(|_| recv_event(&all)).collect();
        let ids: Vec<&str> = events
            .iter()
            .filter_map(|event| event.id.as_deref())
            .collect();
        assert_eq!(ids, vec!["1", "2", "3"]);

        // Live event after subscribing is delivered to matching filters.
        broker.publish("task-1", "task.stopped", json!({"stopped": true}));
        assert_eq!(recv_event(&replay).id.as_deref(), Some("4"));
        assert_eq!(recv_event(&all).id.as_deref(), Some("4"));
        assert!(matches!(
            replay.recv_timeout(Duration::from_millis(30)),
            StreamRecv::Timeout
        ));
    }

    #[test]
    fn log_is_bounded_and_drops_oldest_events() {
        let broker = AgentEventBroker::default();
        for index in 0..(MAX_AGENT_EVENTS + 5) {
            broker.publish("task-1", "task.tick", json!({"n": index}));
        }
        let snapshot = broker.snapshot();
        assert_eq!(snapshot.len(), MAX_AGENT_EVENTS);
        assert_eq!(snapshot[0]["seq"], 6);
        assert_eq!(snapshot.last().unwrap()["seq"], MAX_AGENT_EVENTS + 5);
        let replay = broker
            .subscribe(None, Some(MAX_AGENT_EVENTS as u64))
            .unwrap();
        let events: Vec<SseEvent> = (0..5).map(|_| recv_event(&replay)).collect();
        assert_eq!(events[0].id.as_deref(), Some("101"));
        assert_eq!(events[4].id.as_deref(), Some("105"));
    }

    #[test]
    fn subscriber_limit_and_drop_cleanup() {
        let broker = AgentEventBroker::default();
        let mut subscriptions = Vec::new();
        for _ in 0..MAX_AGENT_EVENT_SUBSCRIBERS {
            subscriptions.push(broker.subscribe(None, None).unwrap());
        }
        let error = broker.subscribe(None, None).err().expect("limit");
        assert_eq!(error.status, 429);
        assert_eq!(error.code, "agent_events_limit");
        subscriptions.pop();
        assert!(broker.subscribe(None, None).is_ok());
    }

    #[test]
    fn handle_sse_validates_accept_query_and_returns_stream_headers() {
        let broker = AgentEventBroker::default();
        let headers = vec![("Accept".into(), "text/event-stream".into())];
        let stream = broker
            .handle_sse(&headers, None, Duration::from_millis(50))
            .unwrap();
        assert_eq!(stream.headers[0].0, "Content-Type");
        assert_eq!(stream.headers[0].1, "text/event-stream");
        assert_eq!(stream.keep_alive, Duration::from_millis(50));

        let missing = broker
            .handle_sse(&[], None, Duration::from_millis(50))
            .err()
            .expect("sse_required");
        assert_eq!(missing.status, 406);
        assert_eq!(missing.code, "sse_required");
        let unknown = broker
            .handle_sse(&headers, Some("other=1"), Duration::from_millis(50))
            .err()
            .expect("invalid_args");
        assert_eq!(unknown.status, 400);
        assert_eq!(unknown.code, "invalid_args");
        let bad = broker
            .handle_sse(&headers, Some("run_id="), Duration::from_millis(50))
            .err()
            .expect("invalid_args");
        assert_eq!(bad.status, 400);
    }
}
