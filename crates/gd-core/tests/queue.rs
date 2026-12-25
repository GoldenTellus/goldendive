//! Persistent Desk/live queue tests (bounded metadata, priority/FIFO, steer/abort, recovery).
mod support_engine;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use gd_core::{
    AbortOutcome, ActionEffect, ActionPlan, Engine, HostProbe, ManualClock, NewSlot,
    PersistentQueue, Priority, QueueConfig, QueueKind, RunOptions, SteerOutcome, Step,
};
use gd_protocol::Mode;
use serde_json::json;
use support_engine::RecordingExecutor;

static DIR_SEQ: AtomicU64 = AtomicU64::new(1);

struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "gd-core-queue-{}-{}-{}",
            std::process::id(),
            DIR_SEQ.fetch_add(1, Ordering::SeqCst),
            name
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("temp dir");
        Self(path)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct FakeProbe {
    alive: Mutex<HashSet<u32>>,
}

impl FakeProbe {
    fn new(alive: &[u32]) -> Self {
        Self {
            alive: Mutex::new(alive.iter().copied().collect()),
        }
    }
    fn set(&self, alive: &[u32]) {
        *self.alive.lock().expect("lock") = alive.iter().copied().collect();
    }
}

impl HostProbe for FakeProbe {
    fn is_alive(&self, pid: u32) -> bool {
        self.alive.lock().expect("lock").contains(&pid)
    }
}

fn config(
    capacity: usize,
    ttl_ms: u64,
    clock: &Arc<ManualClock>,
    probe: &Arc<FakeProbe>,
) -> QueueConfig {
    QueueConfig {
        capacity,
        ttl_ms,
        clock: clock.clone() as Arc<dyn gd_core::Clock>,
        probe: probe.clone() as Arc<dyn HostProbe>,
    }
}

#[test]
fn priority_fifo_bounded_and_expiry() {
    let dir = TestDir::new("order");
    let clock = Arc::new(ManualClock::new(1_000));
    let probe = Arc::new(FakeProbe::new(&[]));
    let queue = PersistentQueue::open_with(
        dir.path(),
        QueueKind::Live,
        config(3, 10_000, &clock, &probe),
    )
    .expect("open");
    assert_eq!(queue.kind(), QueueKind::Live);
    let low = queue
        .enqueue(
            NewSlot::new("low")
                .with_priority(Priority::Low)
                .with_id("low"),
        )
        .unwrap();
    let n1 = queue.enqueue(NewSlot::new("n1").with_id("n1")).unwrap();
    let n2 = queue.enqueue(NewSlot::new("n2").with_id("n2")).unwrap();
    let high = queue.enqueue(
        NewSlot::new("high")
            .with_priority(Priority::High)
            .with_id("high"),
    );
    assert_eq!(high.unwrap_err().code, "queue_full");
    let ids: Vec<String> = queue.list().unwrap().into_iter().map(|s| s.id).collect();
    assert_eq!(ids, vec!["n1", "n2", "low"]);
    assert_eq!(low.seq + 1, n1.seq);
    assert_eq!(n1.seq + 1, n2.seq);
    assert_eq!(queue.peek_next().unwrap().unwrap().id, "n1");
    clock.advance(10_001);
    assert!(queue.list().unwrap().is_empty());
    let ok = queue
        .enqueue(NewSlot::new("fresh").with_id("fresh"))
        .unwrap();
    assert_eq!(ok.id, "fresh");
    let err = queue
        .enqueue(NewSlot::new("bad").with_id("bad/id"))
        .unwrap_err();
    assert_eq!(err.code, "invalid_args");
    queue.enqueue(NewSlot::new("n1").with_id("n1")).unwrap();
    let dup = queue
        .enqueue(NewSlot::new("dup").with_id("n1"))
        .unwrap_err();
    assert_eq!(dup.code, "duplicate_slot");
}

#[test]
fn persistence_recovery_and_no_secrets_on_disk() {
    let dir = TestDir::new("persist");
    let clock = Arc::new(ManualClock::new(1_000));
    let probe = Arc::new(FakeProbe::new(&[111]));
    let queue = PersistentQueue::open_with(
        dir.path(),
        QueueKind::Desk,
        config(5, 10_000, &clock, &probe),
    )
    .expect("open");
    let first = queue
        .enqueue(
            NewSlot::new("line1\nline2")
                .with_id("job1")
                .with_app("Notes"),
        )
        .unwrap();
    assert_eq!(first.label, "line1 line2");
    queue
        .enqueue(NewSlot::new("second").with_id("job2").with_cursor("c1"))
        .unwrap();
    let lease = queue.acquire("job1", 111).unwrap().expect("head lease");
    assert_eq!(lease.slot_id, "job1");
    assert_eq!(lease.app.as_deref(), Some("notes"));
    let status = queue.status().unwrap();
    assert_eq!(status.holder.as_ref().unwrap().id, "job1");
    assert_eq!(status.waiting.len(), 1);
    assert!(
        queue.acquire("job1", 111).unwrap().is_some(),
        "idempotent same pid"
    );
    assert!(queue.acquire("job2", 222).unwrap().is_none(), "held");
    let state_path = dir.path().join("queue.json");
    let raw = std::fs::read_to_string(&state_path).unwrap();
    assert!(raw.contains("\"version\":1"));
    assert!(raw.contains("\"job1\""));
    for forbidden in ["password", "s3cr3t", "\"steps\"", "\"args\"", "secret"] {
        assert!(
            !raw.to_lowercase().contains(&forbidden.to_lowercase()),
            "found {forbidden}"
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&state_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let holder_mode = std::fs::metadata(dir.path().join("holder.lock"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(holder_mode, 0o600);
    }

    let reopened = PersistentQueue::open_with(
        dir.path(),
        QueueKind::Desk,
        config(5, 10_000, &clock, &probe),
    )
    .expect("reopen");
    let report = reopened.recovery_report();
    assert!(!report.holder_cleared);
    assert_eq!(report.dropped_interrupted, 0);
    let status = reopened.status().unwrap();
    assert_eq!(status.holder.as_ref().unwrap().id, "job1");
    assert_eq!(status.waiting[0].id, "job2");

    probe.set(&[]);
    let recovered = PersistentQueue::open_with(
        dir.path(),
        QueueKind::Desk,
        config(5, 10_000, &clock, &probe),
    )
    .expect("recover dead holder");
    let report = recovered.recovery_report();
    assert!(report.holder_cleared);
    assert_eq!(report.dropped_interrupted, 1);
    assert_eq!(report.loaded, 1);
    let status = recovered.status().unwrap();
    assert!(status.holder.is_none());
    assert_eq!(status.waiting[0].id, "job2");
    assert!(!dir.path().join("holder.lock").exists());
    let lease = recovered.acquire("job2", 222).unwrap().expect("next head");
    assert_eq!(lease.slot_id, "job2");
    assert!(recovered.release("job2", 222).unwrap());
    assert!(recovered.status().unwrap().holder.is_none());
    assert!(recovered.list().unwrap().is_empty());
}

#[test]
fn corrupt_state_fails_closed_and_capacity_truncates() {
    let dir = TestDir::new("corrupt");
    let clock = Arc::new(ManualClock::new(1_000));
    let probe = Arc::new(FakeProbe::new(&[]));
    std::fs::write(dir.path().join("queue.json"), "{not json").unwrap();
    let err = PersistentQueue::open_with(
        dir.path(),
        QueueKind::Live,
        config(4, 10_000, &clock, &probe),
    )
    .err()
    .expect("corrupt");
    assert_eq!(err.code, "queue_corrupt");

    let dir = TestDir::new("truncate");
    let slot = |id: &str, seq: i64, priority: &str| {
        json!({
            "id": id, "label": id, "priority": priority, "seq": seq,
            "kind": "live", "app": null, "cursor": null, "state": "queued",
            "created_at_ms": 1000
        })
    };
    let state = json!({
        "version": 1, "kind": "live", "next_seq": 10, "front_seq": -1,
        "slots": [
            slot("a", 0, "normal"), slot("b", 1, "high"),
            slot("c", 2, "low"), slot("d", 3, "normal")
        ]
    });
    std::fs::write(dir.path().join("queue.json"), state.to_string()).unwrap();
    let queue = PersistentQueue::open_with(
        dir.path(),
        QueueKind::Live,
        config(2, 10_000, &clock, &probe),
    )
    .expect("truncate open");
    let report = queue.recovery_report();
    assert_eq!(report.truncated, 2);
    assert_eq!(report.loaded, 2);
    let ids: Vec<String> = queue.list().unwrap().into_iter().map(|s| s.id).collect();
    assert_eq!(ids, vec!["b", "a"]);

    let kind_err = PersistentQueue::open_with(
        dir.path(),
        QueueKind::Desk,
        config(2, 10_000, &clock, &probe),
    )
    .err()
    .expect("kind mismatch");
    assert_eq!(kind_err.code, "queue_corrupt");
}

#[test]
fn steer_priority_abort_and_cleanup() {
    let dir = TestDir::new("steer");
    let clock = Arc::new(ManualClock::new(1_000));
    let probe = Arc::new(FakeProbe::new(&[7]));
    let queue = PersistentQueue::open_with(
        dir.path(),
        QueueKind::Live,
        config(3, 10_000, &clock, &probe),
    )
    .unwrap();
    for id in ["a", "b", "c"] {
        queue.enqueue(NewSlot::new(id).with_id(id)).unwrap();
    }
    assert!(queue.acquire("b", 7).unwrap().is_none(), "not head");
    assert_eq!(
        queue.steer("c", None).unwrap(),
        SteerOutcome::Queued { position: 1 }
    );
    let ids: Vec<String> = queue.list().unwrap().into_iter().map(|s| s.id).collect();
    assert_eq!(ids, vec!["c", "a", "b"]);
    assert!(queue.set_priority("c", Priority::Low).unwrap());
    let ids: Vec<String> = queue.list().unwrap().into_iter().map(|s| s.id).collect();
    assert_eq!(ids, vec!["a", "b", "c"]);
    let lease = queue.acquire("a", 7).unwrap().expect("head a");
    assert_eq!(
        queue.steer("a", Some("faster\nplease")).unwrap(),
        SteerOutcome::Running { delivered: true }
    );
    let note = queue.steer_note("a").unwrap();
    assert!(!note.contains('\n'));
    assert_eq!(
        queue.steer("missing", None).unwrap(),
        SteerOutcome::NotFound
    );
    let raw = std::fs::read_to_string(dir.path().join("queue.json")).unwrap();
    assert!(!raw.contains("faster"));
    assert_eq!(queue.abort("a").unwrap(), AbortOutcome::CancelledRunning);
    assert!(lease.cancel.is_cancelled());
    assert_eq!(lease.cancel.reason().as_deref(), Some("aborted by queue"));
    assert!(queue.is_aborted("a"));
    assert_eq!(queue.abort("b").unwrap(), AbortOutcome::AbortedQueued);
    assert_eq!(queue.abort("c").unwrap(), AbortOutcome::AbortedQueued);
    assert_eq!(queue.abort("missing").unwrap(), AbortOutcome::NotFound);
    assert!(!queue.release("a", 99).unwrap(), "wrong pid");
    assert!(queue.release("a", 7).unwrap());
    assert!(queue.list().unwrap().is_empty());

    let x = queue.enqueue(NewSlot::new("x").with_id("x")).unwrap();
    let _ = x;
    queue.enqueue(NewSlot::new("y").with_id("y")).unwrap();
    let lease = queue.acquire("x", 7).unwrap().expect("x head");
    assert_eq!(queue.abort_all().unwrap(), 2);
    assert!(lease.cancel.is_cancelled());
    assert_eq!(queue.status().unwrap().waiting.len(), 0);
    assert!(queue.acquire("x", 7).unwrap().is_none());
    assert!(queue.release("x", 7).unwrap());
    assert!(queue.list().unwrap().is_empty());
}

#[tokio::test]
async fn queued_abort_cancels_running_engine_plan() {
    let dir = TestDir::new("engine");
    let clock = Arc::new(ManualClock::new(1_000));
    let probe = Arc::new(FakeProbe::new(&[7]));
    let queue = Arc::new(
        PersistentQueue::open_with(
            dir.path(),
            QueueKind::Live,
            config(4, 10_000, &clock, &probe),
        )
        .unwrap(),
    );
    queue.enqueue(NewSlot::new("job").with_id("job")).unwrap();
    let lease = queue.acquire("job", 7).unwrap().expect("lease");
    let exec = RecordingExecutor::new();
    let q = queue.clone();
    exec.set_on_dispatch(Arc::new(move |_op| {
        let _ = q.abort("job");
    }));
    let plan = ActionPlan::new(
        "p1",
        Mode::Background,
        vec![Step::new("s0", "type"), Step::new("s1", "pointer.click")],
    );
    let opts = RunOptions {
        reset_on_finish: false,
        ..RunOptions::default()
    }
    .with_cancel(lease.cancel_token());
    let out = Engine::run_with(&plan, &exec, &opts).await.unwrap();
    assert!(out.aborted);
    assert_eq!(out.effect, ActionEffect::Partial);
    assert_eq!(out.receipts[0].effect, ActionEffect::Confirmed);
    assert_eq!(out.receipts[1].error_code.as_deref(), Some("cancelled"));
    assert_eq!(exec.ops(), vec!["type"]);
    assert!(queue.release("job", 7).unwrap());
    let status = queue.status().unwrap();
    assert!(status.holder.is_none());
    assert!(status.waiting.is_empty());
    assert_eq!(queue.list().unwrap(), Vec::new());
}
