use std::sync::Arc;
use std::time::Duration;

use gd_mcp::clock::ManualClock;
use gd_mcp::{McpSessionStore, SessionConfig, SessionError, StreamRecv};
use serde_json::json;

fn store(clock: Arc<ManualClock>, config: SessionConfig) -> McpSessionStore {
    McpSessionStore::with_clock(config, clock)
}

#[test]
fn issue_reuse_expiry_and_delete() {
    let clock = Arc::new(ManualClock::new());
    let cfg = SessionConfig {
        ttl: Duration::from_secs(10),
        ..SessionConfig::default()
    };
    let store = store(clock.clone(), cfg);
    let id = store.create_session().unwrap();
    assert_eq!(store.validate(&id).unwrap().id, id);
    clock.advance(Duration::from_secs(5));
    assert!(store.validate(&id).is_ok());
    clock.advance(Duration::from_secs(10));
    assert_eq!(store.validate(&id).unwrap_err(), SessionError::Expired);
    assert_eq!(store.session_count(), 0);
    let id2 = store.create_session().unwrap();
    store.delete_session(&id2).unwrap();
    assert_eq!(store.validate(&id2).unwrap_err(), SessionError::NotFound);
    assert_eq!(
        store.delete_session(&id2).unwrap_err(),
        SessionError::NotFound
    );
}

#[test]
fn limits_and_invalid_ids() {
    let clock = Arc::new(ManualClock::new());
    let cfg = SessionConfig {
        max_sessions: 1,
        ..SessionConfig::default()
    };
    let store = store(clock, cfg);
    let id = store.create_session().unwrap();
    assert_eq!(store.create_session().unwrap_err(), SessionError::Limit);
    for bad in ["", "with space", &"x".repeat(200)] {
        assert_eq!(store.validate(bad).unwrap_err(), SessionError::NotFound);
    }
    assert!(store.validate(&id).is_ok());
}

#[test]
fn publish_replays_after_last_id_and_closes_streams_on_delete() {
    let clock = Arc::new(ManualClock::new());
    let store = store(clock, SessionConfig::default());
    let id = store.create_session().unwrap();
    let sub = store.subscribe(&id, None).unwrap();
    assert_eq!(
        store
            .publish_notification(Some(&id), "notifications/a", None)
            .unwrap(),
        1
    );
    assert!(matches!(
        sub.recv_timeout(Duration::from_millis(50)),
        StreamRecv::Event(_)
    ));
    let _ = store.publish_notification(Some(&id), "notifications/b", Some(json!({"n": 2})));
    drop(sub);
    let replay = store.subscribe(&id, Some(1)).unwrap();
    match replay.recv_timeout(Duration::from_millis(50)) {
        StreamRecv::Event(event) => {
            assert_eq!(event.id.as_deref(), Some("2"));
            assert!(event.data.contains("notifications/b"));
        }
        other => panic!("expected replayed event, got {other:?}"),
    }
    store.delete_session(&id).unwrap();
    assert_eq!(
        replay.recv_timeout(Duration::from_millis(50)),
        StreamRecv::Closed
    );
    assert_eq!(store.subscriber_count(&id), 0);
}

#[test]
fn stream_limits_and_broadcast_are_bounded() {
    let clock = Arc::new(ManualClock::new());
    let cfg = SessionConfig {
        max_streams_per_session: 1,
        ..SessionConfig::default()
    };
    let store = store(clock, cfg);
    let a = store.create_session().unwrap();
    let b = store.create_session().unwrap();
    let _sub = store.subscribe(&a, None).unwrap();
    assert_eq!(
        store.subscribe(&a, None).unwrap_err(),
        SessionError::TooManyStreams
    );
    assert_eq!(
        store
            .publish_notification(None, "notifications/broadcast", None)
            .unwrap(),
        2
    );
    assert_eq!(
        store
            .publish_notification(Some(&a), "notifications/x", None)
            .unwrap(),
        1
    );
    assert_eq!(
        store
            .publish_notification(Some("missing"), "notifications/x", None)
            .unwrap_err(),
        SessionError::NotFound
    );
    assert_eq!(
        store
            .publish_notification(Some(&b), "notifications/x", None)
            .unwrap(),
        1
    );
}

#[test]
fn log_capacity_drops_oldest_events_only() {
    let clock = Arc::new(ManualClock::new());
    let store = store(
        clock,
        SessionConfig {
            event_log_capacity: 2,
            ..SessionConfig::default()
        },
    );
    let id = store.create_session().unwrap();
    for n in 1..=4 {
        let _ = store.publish_notification(Some(&id), "notifications/n", Some(json!({"n": n})));
    }
    let sub = store.subscribe(&id, Some(0)).unwrap();
    let first = sub.recv_timeout(Duration::from_millis(50));
    let second = sub.recv_timeout(Duration::from_millis(50));
    match (first, second) {
        (StreamRecv::Event(a), StreamRecv::Event(b)) => {
            assert_eq!(a.id.as_deref(), Some("3"));
            assert_eq!(b.id.as_deref(), Some("4"));
        }
        other => panic!("expected two retained events, got {other:?}"),
    }
}
