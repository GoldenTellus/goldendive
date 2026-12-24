mod support;

use gd_core::{ActionEffect, ActionPlan, Engine, PlanGroup, PlanResult, Step};
use gd_protocol::Mode;
use support::{element_click, group, plan, ProbeExecutor};

#[test]
fn plan_group_requires_unique_named_cursors_and_2_to_5_plans() {
    let a = plan("a", "left", None, Mode::Background, &[]);
    let b = plan("b", "right", None, Mode::Background, &[]);
    assert!(PlanGroup::new(vec![a.clone(), b.clone()]).is_ok());
    assert!(PlanGroup::new(vec![a.clone()]).is_err());
    assert!(PlanGroup::new(vec![a.clone(), a.clone()]).is_err());
    let six = (0..6)
        .map(|i| {
            plan(
                &format!("p{i}"),
                &format!("c{i}"),
                None,
                Mode::Background,
                &[],
            )
        })
        .collect();
    assert!(PlanGroup::new(six).is_err());
}

#[tokio::test]
async fn run_group_rejects_directly_constructed_invalid_groups() {
    let exec = ProbeExecutor::new();
    let a = plan("a", "left", None, Mode::Background, &[]);
    let one = PlanGroup {
        plans: vec![a.clone()],
    };
    assert_eq!(
        Engine::run_group(&one, &exec).await.unwrap_err().code,
        "invalid_args"
    );
    let dup = PlanGroup {
        plans: vec![a.clone(), a],
    };
    assert_eq!(
        Engine::run_group(&dup, &exec).await.unwrap_err().code,
        "invalid_args"
    );
    let spaced = PlanGroup {
        plans: vec![
            plan("a", "left", None, Mode::Background, &[]),
            plan("b", " left ", None, Mode::Background, &[]),
        ],
    };
    assert_eq!(
        Engine::run_group(&spaced, &exec).await.unwrap_err().code,
        "invalid_args"
    );
}

#[tokio::test]
async fn different_apps_run_concurrently_and_reset_per_plan() {
    let exec = ProbeExecutor::new();
    let g = group(vec![
        plan(
            "p0",
            "left",
            Some("Safari"),
            Mode::Background,
            &["pointer.click"],
        ),
        plan(
            "p1",
            "right",
            Some("Notes"),
            Mode::Background,
            &["pointer.click"],
        ),
    ]);
    let out = Engine::run_group(&g, &exec).await.unwrap();
    assert_eq!(exec.max_active(), 2);
    assert_eq!(out.effect, ActionEffect::Confirmed);
    assert!(matches!(
        out.result("left"),
        Some(PlanResult::Completed(o)) if o.effect == ActionEffect::Confirmed
    ));
    assert!(out.result("right").unwrap().is_ok());
    assert!(out.failed.is_empty() && out.timed_out.is_empty());
    let mut resets = exec.resets();
    resets.sort();
    assert_eq!(
        resets,
        vec![Some("Notes".to_string()), Some("Safari".to_string())]
    );
}

#[tokio::test]
async fn same_app_pointer_only_and_excel_content_steps_overlap() {
    let exec = ProbeExecutor::new();
    let g = group(vec![
        plan(
            "p0",
            "a",
            Some("Excel"),
            Mode::Background,
            &["pointer.click", "pointer.move"],
        ),
        plan("p1", "b", Some("Excel"), Mode::Background, &["excel.write"]),
        plan(
            "p2",
            "c",
            Some("Excel"),
            Mode::Background,
            &["pointer.scroll"],
        ),
    ]);
    let out = Engine::run_group(&g, &exec).await.unwrap();
    assert_eq!(exec.max_active(), 3);
    assert_eq!(out.effect, ActionEffect::Confirmed);
}

async fn assert_same_app_serialized(left: Vec<Step>, right: Vec<Step>) {
    let exec = ProbeExecutor::new();
    let mut a = ActionPlan::new("a", Mode::Background, left);
    a.cursor = Some("a".into());
    a.app = Some("Notes".into());
    let mut b = ActionPlan::new("b", Mode::Background, right);
    b.cursor = Some("b".into());
    b.app = Some("Notes".into());
    let out = Engine::run_group(&PlanGroup::new(vec![a, b]).unwrap(), &exec)
        .await
        .unwrap();
    assert_eq!(exec.max_active(), 1);
    assert_eq!(out.effect, ActionEffect::Confirmed);
}

#[tokio::test]
async fn same_app_typing_key_ax_index_and_gestures_serialize() {
    assert_same_app_serialized(vec![Step::new("s0", "type")], vec![Step::new("s0", "type")]).await;
    assert_same_app_serialized(
        vec![Step::new("s0", "key.chord")],
        vec![Step::new("s0", "key.chord")],
    )
    .await;
    assert_same_app_serialized(vec![element_click("s0")], vec![element_click("s1")]).await;
    assert_same_app_serialized(
        vec![Step::new("s0", "pointer.drag")],
        vec![Step::new("s0", "strokes")],
    )
    .await;
}

#[tokio::test]
async fn missing_app_is_a_global_exclusive_barrier() {
    let exec = ProbeExecutor::new();
    let g = group(vec![
        plan("p0", "a", None, Mode::Background, &["pointer.click"]),
        plan(
            "p1",
            "b",
            Some("Notes"),
            Mode::Background,
            &["pointer.click"],
        ),
    ]);
    let out = Engine::run_group(&g, &exec).await.unwrap();
    assert_eq!(exec.max_active(), 1);
    assert_eq!(out.effect, ActionEffect::Confirmed);
}
