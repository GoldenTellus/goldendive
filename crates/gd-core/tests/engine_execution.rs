mod support_engine;

use std::sync::Arc;
use std::time::{Duration, Instant};

use gd_core::{
    ActionEffect, ActionPlan, CancelToken, CollectEvents, Condition, CoordSpace, Engine,
    EngineEvent, FrameRef, Receipt, RunOptions, Step, Target, WaitOutcome,
};
use gd_protocol::Mode;
use serde_json::json;
use support_engine::RecordingExecutor;

fn plan(mode: Mode, steps: Vec<Step>) -> ActionPlan {
    ActionPlan::new("p1", mode, steps).with_app("Notes")
}

#[tokio::test]
async fn multi_step_resolves_targets_emits_events_and_resets() {
    let exec = RecordingExecutor::new();
    exec.set_frame(1, 1000, 500, Some("c7"));
    let frame = FrameRef {
        seq: Some(1),
        capture_id: Some("c7".into()),
        display: None,
        width: Some(1000),
        height: Some(500),
        scale: None,
        ts: None,
    };
    let steps = vec![
        Step::new("s0", "pointer.move").with_target(Target::Point {
            x: 500.0,
            y: 200.0,
            space: CoordSpace::Norm1000,
        }),
        Step::new("s1", "observe.region").with_target(Target::Region {
            x: 100.0,
            y: 100.0,
            w: 200.0,
            h: 100.0,
            space: CoordSpace::Norm1000,
        }),
        Step::new("s2", "element.press").with_target(Target::Element {
            snapshot_id: "c7".into(),
            index: 5,
        }),
        Step::new("s3", "app.open").with_target(Target::App {
            app: "Notes".into(),
        }),
    ];
    let mut p = plan(Mode::Background, steps);
    p.frame = Some(frame);
    let events = CollectEvents::new();
    let out = Engine::run_with(&p, &exec, &RunOptions::default().with_events(&events))
        .await
        .unwrap();
    assert_eq!(out.effect, ActionEffect::Confirmed);
    assert!(!out.aborted);
    assert_eq!(out.receipts.len(), 4);
    assert_eq!(out.steps_run, 4);
    let sent = exec.dispatched();
    assert_eq!(
        sent[0].target,
        Some(Target::Point {
            x: 500.0,
            y: 100.0,
            space: CoordSpace::Px
        })
    );
    assert_eq!(
        sent[1].target,
        Some(Target::Region {
            x: 100.0,
            y: 50.0,
            w: 200.0,
            h: 50.0,
            space: CoordSpace::Px
        })
    );
    assert_eq!(
        sent[2].target,
        Some(Target::Element {
            snapshot_id: "c7".into(),
            index: 5
        })
    );
    assert_eq!(
        sent[3].target,
        Some(Target::App {
            app: "Notes".into()
        })
    );
    assert_eq!(exec.resets(), vec![Some("Notes".to_string())]);
    let seen = events.events();
    assert!(matches!(
        seen.first(),
        Some(EngineEvent::PlanStarted { step_count: 4, .. })
    ));
    assert!(
        matches!(seen.get(1), Some(EngineEvent::StepStarted { step_id, .. }) if step_id == "s0")
    );
    assert!(matches!(
        seen.iter().rev().nth(1),
        Some(EngineEvent::Reset { .. })
    ));
    assert!(matches!(
        seen.last(),
        Some(EngineEvent::PlanFinished { steps_run: 4, .. })
    ));
    assert_eq!(out.events.len(), seen.len());
}

#[tokio::test]
async fn stale_capture_seq_and_element_snapshots_fail_closed() {
    let stale_capture = || {
        let mut p = plan(Mode::Background, vec![Step::new("s0", "type")]);
        p.frame = Some(FrameRef {
            seq: Some(1),
            capture_id: Some("c6".into()),
            display: None,
            width: Some(1280),
            height: Some(800),
            scale: None,
            ts: None,
        });
        p
    };
    let exec = RecordingExecutor::new();
    exec.set_frame(1, 1280, 800, Some("c7"));
    let out = Engine::run(&stale_capture(), &exec).await.unwrap();
    assert_eq!(out.effect, ActionEffect::Refused);
    assert_eq!(out.receipts[0].error_code.as_deref(), Some("stale_context"));
    assert!(exec.ops().is_empty());
    assert_eq!(exec.resets(), vec![Some("Notes".to_string())]);

    let mut stale_seq = stale_capture();
    stale_seq.frame.as_mut().unwrap().capture_id = Some("c7".into());
    stale_seq.frame.as_mut().unwrap().seq = Some(2);
    let exec = RecordingExecutor::new();
    exec.set_frame(1, 1280, 800, Some("c7"));
    let out = Engine::run(&stale_seq, &exec).await.unwrap();
    assert_eq!(out.receipts[0].error_code.as_deref(), Some("stale_context"));
    assert!(exec.ops().is_empty());

    let element = plan(
        Mode::Background,
        vec![
            Step::new("s0", "element.press").with_target(Target::Element {
                snapshot_id: "c6".into(),
                index: 4,
            }),
        ],
    );
    let exec = RecordingExecutor::new();
    exec.set_frame(1, 1280, 800, Some("c7"));
    let out = Engine::run(&element, &exec).await.unwrap();
    assert_eq!(out.effect, ActionEffect::Refused);
    assert_eq!(out.receipts[0].error_code.as_deref(), Some("stale_target"));
    assert!(exec.ops().is_empty());

    let exec = RecordingExecutor::new();
    exec.fail_frame("timeout");
    let out = Engine::run(&stale_capture(), &exec).await.unwrap();
    assert_eq!(out.effect, ActionEffect::Refused);
    assert_eq!(out.receipts[0].error_code.as_deref(), Some("stale_context"));
    assert!(out.receipts[0]
        .hint
        .as_deref()
        .unwrap()
        .contains("frame refresh failed"));
    assert!(exec.ops().is_empty());

    let element_fail = RecordingExecutor::new();
    element_fail.fail_frame("timeout");
    let out = Engine::run(&element, &element_fail).await.unwrap();
    assert_eq!(out.receipts[0].error_code.as_deref(), Some("stale_context"));
    assert!(out.receipts[0]
        .hint
        .as_deref()
        .unwrap()
        .contains("capture refresh failed"));
}

#[tokio::test]
async fn norm1000_without_frame_dimensions_is_refused() {
    let exec = RecordingExecutor::new();
    exec.set_frame(1, 0, 0, None);
    let p = plan(
        Mode::Background,
        vec![Step::new("s0", "pointer.move").with_target(Target::Point {
            x: 500.0,
            y: 500.0,
            space: CoordSpace::Norm1000,
        })],
    );
    let out = Engine::run(&p, &exec).await.unwrap();
    assert_eq!(out.receipts[0].error_code.as_deref(), Some("stale_context"));
    assert!(exec.ops().is_empty());
}

#[tokio::test]
async fn wait_steps_and_until_use_baseline_and_map_timeouts() {
    let exec = RecordingExecutor::new();
    exec.queue_wait(WaitOutcome::Matched);
    let p = plan(
        Mode::Background,
        vec![Step::new("s0", "wait.condition").with_args(json!({
            "condition": {"ax_contains": "Saved"},
            "timeout_ms": 123
        }))],
    );
    let out = Engine::run(&p, &exec).await.unwrap();
    assert_eq!(out.receipts[0].effect, ActionEffect::Confirmed);
    assert_eq!(out.receipts[0].route.as_deref(), Some("wait"));
    assert_eq!(
        exec.wait_conditions(),
        vec![Condition::AxContains("Saved".into())]
    );
    assert_eq!(exec.wait_baselines(), vec![None]);

    let exec = RecordingExecutor::new();
    exec.queue_wait(WaitOutcome::Matched);
    let p = plan(
        Mode::Background,
        vec![Step::new("s0", "wait.condition").with_args(json!({
            "condition": {"screen_changed": true}
        }))],
    );
    let out = Engine::run(&p, &exec).await.unwrap();
    assert_eq!(out.effect, ActionEffect::Confirmed);
    assert_eq!(exec.wait_baselines(), vec![Some("h1".to_string())]);

    let exec = RecordingExecutor::new();
    exec.queue_wait(WaitOutcome::TimedOut);
    let p = plan(
        Mode::Background,
        vec![
            Step::new("s0", "wait.condition").with_args(json!({
                "condition": {"vision": "dialog visible"},
                "timeout_ms": 50
            })),
            Step::new("s1", "pointer.click"),
        ],
    );
    let out = Engine::run(&p, &exec).await.unwrap();
    assert_eq!(out.effect, ActionEffect::SuspectedNoop);
    assert_eq!(out.receipts.len(), 1);
    assert_eq!(out.receipts[0].error_code.as_deref(), Some("wait_timeout"));
    assert!(exec.ops().is_empty());

    let exec = RecordingExecutor::new();
    exec.queue_wait(WaitOutcome::TimedOut);
    let mut p = plan(Mode::Background, vec![Step::new("s0", "type")]);
    p.until = Some(Condition::AxContains("Done".into()));
    p.timeout_ms = Some(25);
    let out = Engine::run(&p, &exec).await.unwrap();
    assert!(out.timed_out);
    assert_eq!(out.effect, ActionEffect::Confirmed);
    assert_eq!(exec.ops(), vec!["type"]);
}

#[tokio::test]
async fn retries_are_explicit_and_backoff_is_cancellable() {
    let exec = RecordingExecutor::new();
    exec.fail_next("timeout", "first");
    exec.fail_next("timeout", "second");
    let events = CollectEvents::new();
    let opts = RunOptions {
        step_retries: 2,
        ..RunOptions::default()
    }
    .with_events(&events);
    let out = Engine::run_with(
        &plan(Mode::Background, vec![Step::new("s0", "type")]),
        &exec,
        &opts,
    )
    .await
    .unwrap();
    assert_eq!(out.effect, ActionEffect::Confirmed);
    assert_eq!(exec.ops(), vec!["type"]);
    let retries = events
        .events()
        .into_iter()
        .filter(|e| matches!(e, EngineEvent::StepRetry { .. }))
        .count();
    assert_eq!(retries, 2);

    let exec = RecordingExecutor::new();
    exec.fail_next("screen_locked", "locked");
    let opts = RunOptions {
        step_retries: 5,
        ..RunOptions::default()
    };
    let err = Engine::run_with(
        &plan(Mode::Background, vec![Step::new("s0", "type")]),
        &exec,
        &opts,
    )
    .await
    .unwrap_err();
    assert_eq!(err.code, "screen_locked");
    assert_eq!(exec.resets(), vec![Some("Notes".to_string())]);

    let token = Arc::new(CancelToken::new());
    let exec = RecordingExecutor::new();
    exec.fail_next("timeout", "slow");
    *exec.on_fail_cancel.lock().unwrap() = Some(token.clone());
    let started = Instant::now();
    let opts = RunOptions {
        step_retries: 3,
        retry_backoff_ms: 10_000,
        ..RunOptions::default()
    }
    .with_cancel(token.as_ref());
    let out = Engine::run_with(
        &plan(Mode::Background, vec![Step::new("s0", "type")]),
        &exec,
        &opts,
    )
    .await
    .unwrap();
    assert!(started.elapsed() < Duration::from_millis(500));
    assert!(out.aborted);
    assert_eq!(out.effect, ActionEffect::Partial);
    assert_eq!(out.receipts[0].error_code.as_deref(), Some("cancelled"));
    assert!(exec.ops().is_empty());
}

#[tokio::test]
async fn cancellation_and_budgets_stop_at_boundaries() {
    let token = CancelToken::new();
    token.cancel("user stop");
    let exec = RecordingExecutor::new();
    let out = Engine::run_with(
        &plan(
            Mode::Background,
            vec![Step::new("s0", "type"), Step::new("s1", "pointer.click")],
        ),
        &exec,
        &RunOptions::default().with_cancel(&token),
    )
    .await
    .unwrap();
    assert!(out.aborted);
    assert_eq!(out.receipts.len(), 1);
    assert_eq!(out.receipts[0].error_code.as_deref(), Some("cancelled"));
    assert!(exec.ops().is_empty());
    assert_eq!(exec.resets(), vec![Some("Notes".to_string())]);

    let exec = RecordingExecutor::new();
    let opts = RunOptions {
        max_steps: 1,
        ..RunOptions::default()
    };
    let out = Engine::run_with(
        &plan(
            Mode::Background,
            vec![Step::new("s0", "type"), Step::new("s1", "pointer.click")],
        ),
        &exec,
        &opts,
    )
    .await
    .unwrap();
    assert_eq!(out.effect, ActionEffect::Refused);
    assert_eq!(out.receipts.len(), 2);
    assert_eq!(
        out.receipts[1].error_code.as_deref(),
        Some("step_budget_exceeded")
    );
    assert_eq!(exec.ops(), vec!["type"]);

    let exec = RecordingExecutor::new();
    let opts = RunOptions {
        max_duration_ms: Some(0),
        ..RunOptions::default()
    };
    let out = Engine::run_with(
        &plan(Mode::Background, vec![Step::new("s0", "type")]),
        &exec,
        &opts,
    )
    .await
    .unwrap();
    assert_eq!(
        out.receipts[0].error_code.as_deref(),
        Some("budget_exceeded")
    );
    assert!(exec.ops().is_empty());
}

#[tokio::test]
async fn secret_fill_resolves_redacts_and_rejects_plaintext() {
    use gd_core::MapSecretSource;
    use gd_safety::ConfirmDecision;
    use support_engine::FixedApproval;

    let source = MapSecretSource::new([("example.com/me", "s3cr3t-pw")]);
    let approval = FixedApproval::new(ConfirmDecision::Approved);
    let step = Step::new("s0", "secret.fill")
        .with_target(Target::Secret {
            site: "example.com".into(),
            account: Some("me".into()),
        })
        .with_args(json!({"site": "example.com", "account": "me"}));
    let exec = RecordingExecutor::new();
    exec.set_receipt(
        Receipt::confirmed("p", "s0")
            .with_route("secret")
            .with_hint("typed s3cr3t-pw")
            .with_evidence(json!({"readback": "s3cr3t-pw"})),
    );
    let opts = RunOptions::default()
        .with_secrets(&source)
        .with_approval(&approval);
    let out = Engine::run_with(&plan(Mode::Background, vec![step.clone()]), &exec, &opts)
        .await
        .unwrap();
    assert_eq!(out.effect, ActionEffect::Confirmed);
    assert_eq!(approval.calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    let sent = exec.dispatched();
    assert_eq!(sent[0].op, "secret.fill");
    assert_eq!(sent[0].secret.as_deref(), Some("s3cr3t-pw"));
    assert!(sent[0].args.get("password").is_none());
    assert_eq!(out.receipts[0].route.as_deref(), Some("secret"));
    assert_eq!(out.receipts[0].hint.as_deref(), Some("typed [redacted]"));
    assert_eq!(
        out.receipts[0].evidence.as_ref().unwrap()["readback"],
        "[redacted]"
    );
    let event_text = format!("{:?}", out.events);
    assert!(!event_text.contains("s3cr3t-pw"));

    let exec = RecordingExecutor::new();
    let opts = RunOptions::default().with_approval(&approval);
    let out = Engine::run_with(&plan(Mode::Background, vec![step.clone()]), &exec, &opts)
        .await
        .unwrap();
    assert_eq!(
        out.receipts[0].error_code.as_deref(),
        Some("secret_unavailable")
    );
    assert!(exec.ops().is_empty());

    let denial = FixedApproval::new(ConfirmDecision::Denied);
    let exec = RecordingExecutor::new();
    let opts = RunOptions::default()
        .with_secrets(&source)
        .with_approval(&denial);
    let out = Engine::run_with(&plan(Mode::Background, vec![step]), &exec, &opts)
        .await
        .unwrap();
    assert_eq!(
        out.receipts[0].error_code.as_deref(),
        Some("confirmation_denied")
    );
    assert!(exec.ops().is_empty());

    let plaintext = Step::new("s0", "secret.fill")
        .with_target(Target::Secret {
            site: "example.com".into(),
            account: None,
        })
        .with_args(json!({"site": "example.com", "password": "leak"}));
    let exec = RecordingExecutor::new();
    let out = Engine::run_with(&plan(Mode::Background, vec![plaintext]), &exec, &opts)
        .await
        .unwrap();
    assert_eq!(out.receipts[0].error_code.as_deref(), Some("invalid_args"));
    assert!(exec.ops().is_empty());
}
