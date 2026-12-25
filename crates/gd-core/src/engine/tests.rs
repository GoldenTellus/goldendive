use gd_protocol::Mode;

use super::*;
use crate::executor::WaitOutcome;
use crate::fake::FakeExecutor;
use crate::ir::{ActionPlan, Condition, CoordSpace, Step, Target};

fn plan(mode: Mode, steps: Vec<Step>) -> ActionPlan {
    ActionPlan::new("p1", mode, steps)
}

#[tokio::test]
async fn dry_run_never_dispatches() {
    let exec = FakeExecutor::new();
    let p = plan(
        Mode::DryRun,
        vec![Step::new("s1", "pointer.click"), Step::new("s2", "type")],
    );
    let out = Engine::run(&p, &exec).await.unwrap();
    assert_eq!(out.receipts.len(), 2);
    assert!(out
        .receipts
        .iter()
        .all(|r| r.effect == ActionEffect::Unverifiable));
    assert!(exec.dispatched_ops().is_empty());
}

#[tokio::test]
async fn guide_allows_whitelist_and_refuses_input() {
    let exec = FakeExecutor::new();
    let p = plan(
        Mode::Guide,
        vec![
            Step::new("s1", "say"),
            Step::new("s2", "pointer.click"),
            Step::new("s3", "overlay.draw"),
        ],
    );
    let out = Engine::run(&p, &exec).await.unwrap();
    assert_eq!(out.receipts.len(), 2);
    assert_eq!(out.receipts[0].effect, ActionEffect::Unverifiable);
    assert_eq!(out.receipts[1].effect, ActionEffect::Refused);
    assert_eq!(out.receipts[1].error_code.as_deref(), Some("guide_refused"));
    assert_eq!(out.effect, ActionEffect::Refused);
    assert!(exec.dispatched_ops().is_empty());
}

#[tokio::test]
async fn background_dispatches_and_aggregates() {
    let exec = FakeExecutor::new();
    let mut step = Step::new("s1", "pointer.click");
    step.target = Some(Target::Point {
        x: 10.0,
        y: 20.0,
        space: CoordSpace::Px,
    });
    let p = plan(Mode::Background, vec![step, Step::new("s2", "type")]);
    let out = Engine::run(&p, &exec).await.unwrap();
    assert_eq!(out.receipts.len(), 2);
    assert_eq!(out.effect, ActionEffect::Confirmed);
    assert_eq!(
        exec.dispatched_ops(),
        vec!["pointer.click".to_string(), "type".to_string()]
    );
}

#[tokio::test]
async fn readonly_refuses_mutating_before_dispatch() {
    let exec = FakeExecutor::new();
    let mut p = plan(
        Mode::Background,
        vec![
            Step::new("s1", "pointer.click"),
            Step::new("s2", "observe.region"),
        ],
    );
    p.readonly = true;
    let out = Engine::run(&p, &exec).await.unwrap();
    assert_eq!(out.receipts.len(), 1);
    assert_eq!(
        out.receipts[0].error_code.as_deref(),
        Some("blocked_readonly")
    );
    assert_eq!(out.effect, ActionEffect::Refused);
    assert!(exec.dispatched_ops().is_empty());
}

#[tokio::test]
async fn until_timeout_sets_flag() {
    let exec = FakeExecutor::new();
    exec.set_wait_outcome(WaitOutcome::TimedOut);
    let mut p = plan(Mode::Background, vec![Step::new("s1", "wait")]);
    p.until = Some(Condition::ScreenChanged);
    p.timeout_ms = Some(500);
    let out = Engine::run(&p, &exec).await.unwrap();
    assert!(out.timed_out);
    assert_eq!(exec.dispatched_ops(), vec!["wait".to_string()]);
}

#[tokio::test]
async fn until_conditions_propagate_and_match_outcomes() {
    for (cond, outcome, expected_timeout) in [
        (
            Condition::AxContains("Saved".into()),
            WaitOutcome::Matched,
            false,
        ),
        (
            Condition::AxAbsent("Spinner".into()),
            WaitOutcome::TimedOut,
            true,
        ),
        (Condition::ScreenChanged, WaitOutcome::Aborted, false),
        (
            Condition::Vision("dialog".into()),
            WaitOutcome::Matched,
            false,
        ),
    ] {
        let exec = FakeExecutor::new();
        exec.set_wait_outcome(outcome);
        let mut p = plan(Mode::Background, vec![Step::new("s1", "wait")]);
        p.until = Some(cond.clone());
        p.timeout_ms = Some(250);
        let out = Engine::run(&p, &exec).await.unwrap();
        assert_eq!(out.timed_out, expected_timeout, "{cond:?}");
        assert_eq!(exec.conditions(), vec![cond]);
    }
}

#[tokio::test]
async fn receipt_errors_from_dispatch_propagate() {
    let exec = FakeExecutor::new();
    exec.fail_next_dispatch("screen_locked");
    let p = plan(Mode::Background, vec![Step::new("s1", "type")]);
    let err = Engine::run(&p, &exec).await.unwrap_err();
    assert_eq!(err.code, "screen_locked");
}
