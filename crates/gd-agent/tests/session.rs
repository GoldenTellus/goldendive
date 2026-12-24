use std::collections::VecDeque;

use gd_agent::{run_session, PlanRequest, Planner, SessionConfig, StopReason};
use gd_core::{ActionEffect, FakeExecutor, Receipt};
use gd_protocol::Mode;

struct Scripted {
    replies: VecDeque<Result<String, String>>,
    seen: Vec<(u8, String)>,
}

impl Scripted {
    fn new(replies: impl IntoIterator<Item = Result<&'static str, &'static str>>) -> Self {
        Self {
            replies: replies
                .into_iter()
                .map(|r| r.map(str::to_string).map_err(str::to_string))
                .collect(),
            seen: Vec::new(),
        }
    }
}

impl Planner for Scripted {
    fn plan(&mut self, request: &PlanRequest<'_>) -> Result<String, String> {
        self.seen.push((request.turn, request.feedback.to_string()));
        self.replies
            .pop_front()
            .unwrap_or_else(|| Err("script exhausted".into()))
    }
}

fn bg_cfg(limits: gd_agent::RunLimits) -> SessionConfig {
    SessionConfig {
        mode: Mode::Background,
        width: Some(1280),
        height: Some(800),
        limits,
        timeout_ms: Some(1000),
    }
}

#[tokio::test]
async fn done_turn_dispatches_say_and_done() {
    let mut planner = Scripted::new([Ok("say \"hi\"\ndone \"finished\"")]);
    let exec = FakeExecutor::new();
    let out = run_session(
        &mut planner,
        &exec,
        "do the thing",
        &bg_cfg(Default::default()),
    )
    .await;
    assert_eq!(out.stop, StopReason::Done);
    assert_eq!(out.done.as_deref(), Some("finished"));
    assert_eq!(out.said, vec!["hi".to_string()]);
    assert_eq!(out.turns, 1);
    assert_eq!(out.effect, ActionEffect::Confirmed);
    assert_eq!(out.receipts.len(), 2);
    assert_eq!(exec.dispatched_ops(), vec!["control.say", "control.done"]);
    assert_eq!(planner.seen.len(), 1);
    assert_eq!(planner.seen[0].0, 0);
}

#[tokio::test]
async fn dry_run_never_dispatches_and_done_still_reported() {
    let mut planner = Scripted::new([Ok("click 10 20\ndone \"x\"")]);
    let exec = FakeExecutor::new();
    let mut cfg = bg_cfg(Default::default());
    cfg.mode = Mode::DryRun;
    let out = run_session(&mut planner, &exec, "goal", &cfg).await;
    assert_eq!(out.stop, StopReason::Done);
    assert_eq!(out.effect, ActionEffect::Unverifiable);
    assert_eq!(out.receipts.len(), 2);
    assert!(exec.dispatched_ops().is_empty());
}

#[tokio::test]
async fn stall_budget_stops_after_unverified_turns() {
    let mut planner = Scripted::new([Ok("click 10 20"), Ok("click 10 20"), Ok("click 10 20")]);
    let exec = FakeExecutor::new();
    for i in 0..3 {
        exec.push_receipt(Receipt::unverifiable("p", format!("s{i}"), "test"));
    }
    let mut limits = gd_agent::RunLimits::from_speed(gd_model::Speed::Fast);
    limits.max_turns = 6;
    limits.stall_turns = 2;
    let out = run_session(&mut planner, &exec, "goal", &bg_cfg(limits)).await;
    assert_eq!(out.stop, StopReason::Stall);
    assert_eq!(out.turns, 2);
    assert_eq!(out.effect, ActionEffect::Unverifiable);
    assert_eq!(exec.dispatched_ops().len(), 2);
    assert_eq!(planner.seen.len(), 2);
    assert!(planner.seen[1].1.contains("turn effect: Unverifiable"));
}

#[tokio::test]
async fn turn_limit_and_planner_mapping_errors_are_stopped() {
    let mut limits = gd_agent::RunLimits::from_speed(gd_model::Speed::Fast);
    limits.max_turns = 2;
    let mut planner = Scripted::new([Ok("wait 10"), Ok("wait 10"), Ok("wait 10")]);
    let exec = FakeExecutor::new();
    let out = run_session(&mut planner, &exec, "goal", &bg_cfg(limits)).await;
    assert_eq!(out.stop, StopReason::TurnLimit);
    assert_eq!(out.turns, 2);
    assert_eq!(
        exec.dispatched_ops(),
        vec!["wait.duration", "wait.duration"]
    );

    let mut planner = Scripted::new([Ok("click 9999 0")]);
    let exec = FakeExecutor::new();
    let out = run_session(&mut planner, &exec, "goal", &bg_cfg(Default::default())).await;
    assert!(matches!(
        out.stop,
        StopReason::MappingError { index: Some(0), .. }
    ));
    assert_eq!(out.turns, 1);
    assert!(exec.dispatched_ops().is_empty());

    let mut planner = Scripted::new([Err("provider unavailable")]);
    let exec = FakeExecutor::new();
    let out = run_session(&mut planner, &exec, "goal", &bg_cfg(Default::default())).await;
    assert_eq!(
        out.stop,
        StopReason::PlannerError("provider unavailable".into())
    );
    assert_eq!(out.turns, 0);
}

#[tokio::test]
async fn prose_turn_requests_corrected_plan_and_reports_feedback() {
    let mut planner = Scripted::new([Ok("just some prose"), Ok("done \"ok\"")]);
    let exec = FakeExecutor::new();
    let out = run_session(&mut planner, &exec, "goal", &bg_cfg(Default::default())).await;
    assert_eq!(out.stop, StopReason::Done);
    assert_eq!(out.turns, 2);
    assert_eq!(planner.seen.len(), 2);
    assert!(planner.seen[1].1.contains("no commands produced"));
}
