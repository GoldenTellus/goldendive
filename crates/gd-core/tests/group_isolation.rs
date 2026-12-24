mod support;

use gd_core::{ActionEffect, Condition, Engine, FakeExecutor, WaitOutcome};
use gd_protocol::Mode;
use support::{group, plan, ProbeExecutor};

#[tokio::test]
async fn draw_steps_are_refused_and_not_dispatched() {
    let exec = ProbeExecutor::new();
    let g = group(vec![
        plan(
            "p0",
            "a",
            Some("Sketch"),
            Mode::Background,
            &["pointer.click", "canvas.draw", "type"],
        ),
        plan(
            "p1",
            "b",
            Some("Notes"),
            Mode::Background,
            &["pointer.click"],
        ),
    ]);
    let out = Engine::run_group(&g, &exec).await.unwrap();
    let a = out.result("a").unwrap().outcome().unwrap();
    assert_eq!(a.receipts.len(), 2);
    assert_eq!(a.receipts[0].effect, ActionEffect::Confirmed);
    assert_eq!(a.receipts[1].effect, ActionEffect::Refused);
    assert_eq!(a.receipts[1].error_code.as_deref(), Some("draw_refused"));
    let ops = exec.ops();
    assert!(!ops.iter().any(|op| op.contains("draw")));
    assert_eq!(ops.len(), 2);
    assert_eq!(out.effect, ActionEffect::Refused);
}

#[tokio::test]
async fn guide_dry_run_and_readonly_rules_remain_per_plan() {
    let exec = ProbeExecutor::new();
    let mut readonly = plan("p2", "readonly", Some("Notes"), Mode::Background, &["type"]);
    readonly.readonly = true;
    let g = group(vec![
        plan(
            "p0",
            "guide",
            Some("Notes"),
            Mode::Guide,
            &["say", "overlay.draw", "pointer.click"],
        ),
        plan("p1", "dry", Some("Notes"), Mode::DryRun, &["type"]),
        readonly,
    ]);
    let out = Engine::run_group(&g, &exec).await.unwrap();
    assert!(exec.ops().is_empty());
    let guide = out.result("guide").unwrap().outcome().unwrap();
    assert_eq!(guide.receipts.len(), 3);
    assert_eq!(guide.receipts[0].effect, ActionEffect::Unverifiable);
    assert_eq!(guide.receipts[1].effect, ActionEffect::Unverifiable);
    assert_eq!(
        guide.receipts[2].error_code.as_deref(),
        Some("guide_refused")
    );
    let dry = out.result("dry").unwrap().outcome().unwrap();
    assert_eq!(dry.receipts[0].route.as_deref(), Some("dry-run"));
    let ro = out.result("readonly").unwrap().outcome().unwrap();
    assert_eq!(ro.receipts.len(), 1);
    assert_eq!(
        ro.receipts[0].error_code.as_deref(),
        Some("blocked_readonly")
    );
    assert_eq!(out.effect, ActionEffect::Refused);
}

#[tokio::test]
async fn failure_is_isolated_per_cursor() {
    let exec = ProbeExecutor::failing("bad", "screen_locked");
    let g = group(vec![
        plan("bad", "left", Some("Notes"), Mode::Background, &["type"]),
        plan(
            "good",
            "right",
            Some("Safari"),
            Mode::Background,
            &["pointer.click"],
        ),
    ]);
    let out = Engine::run_group(&g, &exec).await.unwrap();
    let err = out.result("left").unwrap().error().expect("bad failed");
    assert_eq!(err.code, "screen_locked");
    let good = out.result("right").unwrap().outcome().expect("good ran");
    assert_eq!(good.effect, ActionEffect::Confirmed);
    assert_eq!(out.failed, vec!["left".to_string()]);
    assert_eq!(out.effect, ActionEffect::Refused);
    let mut resets = exec.resets();
    resets.sort();
    assert_eq!(
        resets,
        vec![Some("Notes".to_string()), Some("Safari".to_string())]
    );
}

#[tokio::test]
async fn timeout_is_isolated_per_cursor() {
    let exec = ProbeExecutor::slow("slow", std::time::Duration::from_millis(500));
    let mut slow = plan("slow", "left", Some("Notes"), Mode::Background, &["type"]);
    slow.timeout_ms = Some(20);
    let g = group(vec![
        slow,
        plan(
            "fast",
            "right",
            Some("Safari"),
            Mode::Background,
            &["pointer.click"],
        ),
    ]);
    let started = std::time::Instant::now();
    let out = Engine::run_group(&g, &exec).await.unwrap();
    assert!(started.elapsed() < std::time::Duration::from_millis(400));
    let err = out.result("left").unwrap().error().expect("slow timed out");
    assert_eq!(err.code, "timeout");
    assert!(out.result("right").unwrap().is_ok());
    assert_eq!(out.timed_out, vec!["left".to_string()]);
    assert_eq!(out.failed, vec!["left".to_string()]);
}

#[tokio::test]
async fn until_timeout_is_reported_per_cursor() {
    let exec = FakeExecutor::new();
    exec.set_wait_outcome(WaitOutcome::TimedOut);
    let mut waiting = plan("wait", "left", Some("Notes"), Mode::Background, &["wait"]);
    waiting.until = Some(Condition::ScreenChanged);
    waiting.timeout_ms = Some(500);
    let g = group(vec![
        waiting,
        plan(
            "ok",
            "right",
            Some("Safari"),
            Mode::Background,
            &["pointer.click"],
        ),
    ]);
    let out = Engine::run_group(&g, &exec).await.unwrap();
    let left = out.result("left").unwrap().outcome().unwrap();
    assert!(left.timed_out);
    assert_eq!(out.timed_out, vec!["left".to_string()]);
    assert!(out.failed.is_empty());
    assert_eq!(out.effect, ActionEffect::Confirmed);
}
