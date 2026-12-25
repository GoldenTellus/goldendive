mod support;

use std::sync::Arc;
use std::time::{Duration, Instant};

use gd_core::{ActionEffect, CancelToken, Engine, GroupOptions, PlanResult, RunOptions};
use gd_protocol::Mode;
use support::{group, plan, ProbeExecutor};

#[tokio::test]
async fn group_reports_deterministic_input_order() {
    let exec = ProbeExecutor::new();
    let g = group(vec![
        plan(
            "pz",
            "zeta",
            Some("Notes"),
            Mode::Background,
            &["pointer.click"],
        ),
        plan(
            "pa",
            "alpha",
            Some("Safari"),
            Mode::Background,
            &["pointer.click"],
        ),
        plan(
            "pm",
            "mid",
            Some("Calculator"),
            Mode::Background,
            &["pointer.click"],
        ),
    ]);
    let out = Engine::run_group(&g, &exec).await.unwrap();
    assert_eq!(
        out.order,
        vec!["zeta".to_string(), "alpha".to_string(), "mid".to_string()]
    );
    let keys: Vec<&String> = out.results.keys().collect();
    assert_eq!(keys, vec!["alpha", "mid", "zeta"]);
    assert_eq!(out.effect, ActionEffect::Confirmed);
    assert_eq!(exec.max_active(), 3);
}

#[tokio::test]
async fn reset_all_on_failure_adds_global_reset() {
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
    let opts = GroupOptions {
        reset_all_on_failure: true,
        ..GroupOptions::default()
    };
    let out = Engine::run_group_with(&g, &exec, &opts).await.unwrap();
    assert_eq!(out.failed, vec!["left".to_string()]);
    assert!(
        matches!(out.result("left"), Some(PlanResult::Failed(err)) if err.code == "screen_locked")
    );
    assert_eq!(out.effect, ActionEffect::Refused);
    let mut resets = exec.resets();
    resets.sort();
    assert_eq!(
        resets,
        vec![None, Some("Notes".to_string()), Some("Safari".to_string())]
    );

    let exec = ProbeExecutor::new();
    let g = group(vec![
        plan(
            "a",
            "left",
            Some("Notes"),
            Mode::Background,
            &["pointer.click"],
        ),
        plan(
            "b",
            "right",
            Some("Safari"),
            Mode::Background,
            &["pointer.click"],
        ),
    ]);
    let out = Engine::run_group_with(&g, &exec, &opts).await.unwrap();
    assert_eq!(out.effect, ActionEffect::Confirmed);
    assert!(!exec.resets().contains(&None));
}

#[tokio::test]
async fn shared_cancel_token_aborts_every_plan() {
    let token = Arc::new(CancelToken::new());
    token.cancel("operator abort");
    let exec = ProbeExecutor::new();
    let g = group(vec![
        plan(
            "a",
            "left",
            Some("Notes"),
            Mode::Background,
            &["pointer.click"],
        ),
        plan(
            "b",
            "right",
            Some("Safari"),
            Mode::Background,
            &["pointer.click"],
        ),
    ]);
    let opts = GroupOptions {
        run: RunOptions {
            reset_on_finish: false,
            cancel: Some(token.as_ref()),
            ..RunOptions::default()
        },
        reset_all_on_failure: true,
        plan_timeout_ms: None,
    };
    let out = Engine::run_group_with(&g, &exec, &opts).await.unwrap();
    assert_eq!(out.effect, ActionEffect::Partial);
    for cursor in ["left", "right"] {
        let outcome = out.result(cursor).unwrap().outcome().expect("completed");
        assert!(outcome.aborted);
        assert_eq!(outcome.receipts[0].error_code.as_deref(), Some("cancelled"));
    }
    assert!(exec.ops().is_empty());
    assert!(out.failed.is_empty());
    let mut resets = exec.resets();
    resets.sort();
    assert_eq!(
        resets,
        vec![None, Some("Notes".to_string()), Some("Safari".to_string())]
    );
}

#[tokio::test]
async fn group_plan_timeout_override_is_enforced() {
    let exec = ProbeExecutor::slow("slow", Duration::from_millis(500));
    let g = group(vec![
        plan("slow", "left", Some("Notes"), Mode::Background, &["type"]),
        plan(
            "fast",
            "right",
            Some("Safari"),
            Mode::Background,
            &["pointer.click"],
        ),
    ]);
    let opts = GroupOptions {
        plan_timeout_ms: Some(20),
        ..GroupOptions::default()
    };
    let started = Instant::now();
    let out = Engine::run_group_with(&g, &exec, &opts).await.unwrap();
    assert!(started.elapsed() < Duration::from_millis(400));
    assert_eq!(out.timed_out, vec!["left".to_string()]);
    assert_eq!(out.failed, vec!["left".to_string()]);
    assert!(out.result("right").unwrap().is_ok());
}
