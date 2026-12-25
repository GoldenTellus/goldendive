mod support_engine;

use std::sync::Arc;
use std::time::{Duration, Instant};

use gd_core::{
    plan_from_value, validate_step, ActionEffect, ActionPlan, CancelToken, Engine, MappingClass,
    OpenSkydiveContext, RunOptions, Step, WaitOutcome,
};
use gd_protocol::Mode;
use serde_json::json;
use support_engine::RecordingExecutor;

fn plan(mode: Mode, steps: Vec<Step>) -> ActionPlan {
    ActionPlan::new("p1", mode, steps).with_app("Notes")
}

#[tokio::test]
async fn step_timeout_races_dispatch_and_stops_plan_without_retry() {
    let exec = RecordingExecutor::new();
    exec.set_dispatch_delay_ms(5_000);
    let steps = vec![
        Step::new("s0", "type").with_timeout_ms(25),
        Step::new("s1", "pointer.click"),
    ];
    let opts = RunOptions {
        step_retries: 3,
        ..RunOptions::default()
    };
    let started = Instant::now();
    let out = Engine::run_with(&plan(Mode::Background, steps), &exec, &opts)
        .await
        .unwrap();
    assert!(started.elapsed() < Duration::from_millis(500));
    assert_eq!(out.receipts.len(), 1);
    let receipt = &out.receipts[0];
    assert_eq!(receipt.step_id.as_deref(), Some("s0"));
    assert!(!receipt.ok);
    assert_eq!(receipt.effect, ActionEffect::Unverifiable);
    assert_eq!(receipt.error_code.as_deref(), Some("step_timeout"));
    assert!(receipt.hint.as_deref().unwrap().contains("25 ms"));
    assert_eq!(out.effect, ActionEffect::Unverifiable);
    assert_eq!(out.steps_run, 1);
    assert_eq!(exec.ops(), vec!["type"]);
}

#[tokio::test]
async fn fast_step_with_timeout_succeeds_and_absent_timeout_dispatches_normally() {
    let exec = RecordingExecutor::new();
    let steps = vec![
        Step::new("s0", "type").with_timeout_ms(1_000),
        Step::new("s1", "pointer.click"),
    ];
    let out = Engine::run(&plan(Mode::Background, steps), &exec)
        .await
        .unwrap();
    assert_eq!(out.effect, ActionEffect::Confirmed);
    assert_eq!(out.receipts.len(), 2);
    assert_eq!(exec.ops(), vec!["type", "pointer.click"]);
}

#[tokio::test]
async fn legacy_args_timeout_ms_also_races_dispatch() {
    let exec = RecordingExecutor::new();
    exec.set_dispatch_delay_ms(5_000);
    let step = Step::new("s0", "type").with_args(json!({"timeout_ms": 20}));
    let started = Instant::now();
    let out = Engine::run(&plan(Mode::Background, vec![step]), &exec)
        .await
        .unwrap();
    assert!(started.elapsed() < Duration::from_millis(500));
    assert_eq!(out.receipts[0].error_code.as_deref(), Some("step_timeout"));
    assert_eq!(exec.ops(), vec!["type"]);
}

#[tokio::test]
async fn cancellation_during_dispatch_aborts_plan() {
    for timeout_ms in [None, Some(4_000)] {
        let token = Arc::new(CancelToken::new());
        let exec = RecordingExecutor::new();
        exec.set_dispatch_delay_ms(5_000);
        let mut step = Step::new("s0", "type");
        step.timeout_ms = timeout_ms;
        let canceller = {
            let token = token.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(20)).await;
                token.cancel("user stop");
            })
        };
        let started = Instant::now();
        let opts = RunOptions::default().with_cancel(token.as_ref());
        let out = Engine::run_with(&plan(Mode::Background, vec![step]), &exec, &opts)
            .await
            .unwrap();
        canceller.await.unwrap();
        assert!(started.elapsed() < Duration::from_millis(1_000));
        assert!(out.aborted);
        assert_eq!(out.effect, ActionEffect::Partial);
        assert_eq!(out.receipts.len(), 1);
        assert_eq!(out.receipts[0].error_code.as_deref(), Some("cancelled"));
        assert_eq!(out.receipts[0].hint.as_deref(), Some("user stop"));
        assert_eq!(exec.ops(), vec!["type"]);
    }
}

#[tokio::test]
async fn wait_steps_honor_step_timeout_over_plan_default() {
    let exec = RecordingExecutor::new();
    exec.queue_wait(WaitOutcome::Matched);
    let step = Step::new("s0", "wait.condition")
        .with_args(json!({"condition": {"ax_contains": "Saved"}}))
        .with_timeout_ms(777);
    let mut p = plan(Mode::Background, vec![step]);
    p.timeout_ms = Some(50);
    let out = Engine::run(&p, &exec).await.unwrap();
    assert_eq!(out.effect, ActionEffect::Confirmed);
    assert_eq!(exec.wait_timeouts(), vec![777]);
}

#[test]
fn openskydive_steps_accept_timeout_ms_and_preserve_wait_args() {
    let ctx = OpenSkydiveContext::default();
    let p = plan_from_value(
        "p",
        Mode::Background,
        &json!({
            "app": "Notes",
            "timeout_ms": 5000,
            "steps": [
                {"key": "Escape", "timeout_ms": 300},
                {"type": "hello", "timeout_ms": 2000},
                {"wait": {"ax_contains": "Saved"}, "timeout_ms": 1500}
            ]
        }),
        &ctx,
    )
    .unwrap();
    assert_eq!(p.timeout_ms, Some(5000));
    assert_eq!(p.steps[0].op, "key.chord");
    assert_eq!(p.steps[0].timeout_ms, Some(300));
    assert_eq!(p.steps[1].op, "text.type");
    assert_eq!(p.steps[1].timeout_ms, Some(2000));
    assert_eq!(p.steps[2].op, "wait.condition");
    assert_eq!(p.steps[2].timeout_ms, Some(1500));
    assert_eq!(p.steps[2].args["timeout_ms"], 1500);

    let null_timeout = plan_from_value(
        "p",
        Mode::Background,
        &json!({"app": "Notes", "steps": [{"key": "Escape", "timeout_ms": null}]}),
        &ctx,
    )
    .unwrap();
    assert_eq!(null_timeout.steps[0].timeout_ms, None);
}

#[test]
fn openskydive_rejects_invalid_timeout_ms() {
    let ctx = OpenSkydiveContext::default();
    for bad in [
        json!(0),
        json!(-1),
        json!(1.5),
        json!(600_001),
        json!("100"),
        json!(true),
    ] {
        let step = json!({"app": "Notes", "steps": [{"key": "Escape", "timeout_ms": bad}]});
        let err = plan_from_value("p", Mode::Background, &step, &ctx).unwrap_err();
        assert_eq!(err.class, Some(MappingClass::Units), "{bad}: {err:?}");
        assert_eq!(err.field.as_deref(), Some("timeout_ms"));
    }
    let wait = json!({
        "app": "Notes",
        "steps": [{"wait": {"ax_contains": "x"}, "timeout_ms": 0}]
    });
    let err = plan_from_value("p", Mode::Background, &wait, &ctx).unwrap_err();
    assert_eq!(err.class, Some(MappingClass::Units));
    let plan_timeout = json!({"app": "Notes", "steps": [{"key": "Escape"}], "timeout_ms": 0});
    let err = plan_from_value("p", Mode::Background, &plan_timeout, &ctx).unwrap_err();
    assert_eq!(err.class, Some(MappingClass::Units));
}

#[test]
fn step_timeout_validation_bounds_and_legacy_args() {
    assert!(validate_step(&Step::new("s", "type").with_timeout_ms(1)).is_ok());
    assert!(validate_step(&Step::new("s", "type").with_timeout_ms(600_000)).is_ok());
    for bad in [0, 600_001] {
        let err = validate_step(&Step::new("s", "type").with_timeout_ms(bad)).unwrap_err();
        assert_eq!(err.code, "invalid_args");
    }
    let legacy = Step::new("s", "type").with_args(json!({"timeout_ms": 100}));
    assert!(validate_step(&legacy).is_ok());
    for bad in [
        json!(0),
        json!(-1),
        json!(1.5),
        json!(600_001),
        json!("100"),
    ] {
        let step = Step::new("s", "type").with_args(json!({"timeout_ms": bad}));
        let err = validate_step(&step).unwrap_err();
        assert_eq!(err.code, "invalid_args", "{bad}");
    }
}

#[test]
fn step_timeout_serde_roundtrip_and_default() {
    let plain = Step::new("s0", "type");
    let value = serde_json::to_value(&plain).unwrap();
    assert!(value.get("timeout_ms").is_none());
    let legacy: Step = serde_json::from_value(json!({
        "step_id": "s0",
        "op": "type",
        "target": null,
        "args": null
    }))
    .unwrap();
    assert_eq!(legacy.timeout_ms, None);
    let timed = Step::new("s1", "type").with_timeout_ms(250);
    let value = serde_json::to_value(&timed).unwrap();
    assert_eq!(value["timeout_ms"], 250);
    let parsed: Step = serde_json::from_value(value).unwrap();
    assert_eq!(parsed, timed);
}
