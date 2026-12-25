use super::*;
use gd_core::{ActionEffect, EngineEvent, WaitOutcome};
use gd_protocol::Mode;

#[test]
fn maps_step_lifecycle_without_args() {
    let started = map_engine_event(
        "task-1",
        &EngineEvent::StepStarted {
            plan_id: "p".into(),
            step_id: "s1".into(),
            op: "text.type".into(),
            index: 0,
        },
    );
    assert_eq!(started.task_id, "task-1");
    assert_eq!(started.event, "step_started");
    assert_eq!(started.op.as_deref(), Some("text.type"));
    let json = serde_json::to_string(&started).unwrap();
    assert!(json.contains("\"taskId\":\"task-1\""));

    let finished = map_engine_event(
        "task-1",
        &EngineEvent::StepFinished {
            plan_id: "p".into(),
            step_id: "s1".into(),
            op: "text.type".into(),
            index: 0,
            effect: ActionEffect::Confirmed,
            ok: true,
            route: Some("ax".into()),
            error_code: None,
        },
    );
    assert_eq!(finished.event, "step_finished");
    assert_eq!(finished.effect.as_deref(), Some("confirmed"));
    assert_eq!(finished.ok, Some(true));
    assert_eq!(finished.route.as_deref(), Some("ax"));
}

#[test]
fn maps_plan_wait_cancel_and_reset_events() {
    let plan = map_engine_event(
        "t",
        &EngineEvent::PlanFinished {
            plan_id: "p".into(),
            effect: ActionEffect::Partial,
            timed_out: false,
            aborted: true,
            steps_run: 2,
        },
    );
    assert_eq!(plan.event, "plan_finished");
    assert_eq!(plan.effect.as_deref(), Some("partial"));
    assert_eq!(plan.aborted, Some(true));
    assert_eq!(plan.steps_run, Some(2));

    let wait = map_engine_event(
        "t",
        &EngineEvent::WaitFinished {
            plan_id: "p".into(),
            step_id: None,
            outcome: WaitOutcome::TimedOut,
        },
    );
    assert_eq!(wait.outcome.as_deref(), Some("timed_out"));

    let cancel = map_engine_event(
        "t",
        &EngineEvent::PlanCancelled {
            plan_id: "p".into(),
            reason: "stopped".into(),
        },
    );
    assert_eq!(cancel.reason.as_deref(), Some("stopped"));

    let reset = map_engine_event(
        "t",
        &EngineEvent::Reset {
            plan_id: "p".into(),
            app: Some("Safari".into()),
            reason: "finished".into(),
        },
    );
    assert_eq!(reset.app.as_deref(), Some("Safari"));

    let started = map_engine_event(
        "t",
        &EngineEvent::PlanStarted {
            plan_id: "p".into(),
            cursor: None,
            mode: Mode::DryRun,
            step_count: 1,
        },
    );
    assert_eq!(started.mode.as_deref(), Some("dry-run"));
    assert_eq!(started.step_count, Some(1));
}
