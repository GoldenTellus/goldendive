mod support_engine;

use std::sync::atomic::Ordering;

use gd_core::{
    ActionEffect, ActionPlan, EgressHook, Engine, RunOptions, StaticAllowlist, Step, Target,
};
use gd_protocol::Mode;
use gd_safety::{Caller, ConfirmDecision, EgressPolicy};
use serde_json::json;
use support_engine::{FixedApproval, FixedConsent, RecordingExecutor};

fn plan(mode: Mode, steps: Vec<Step>) -> ActionPlan {
    ActionPlan::new("p1", mode, steps).with_app("Notes")
}

#[tokio::test]
async fn safety_confirm_and_hard_deny_gate_mutating_steps() {
    let risky = Step::new("s0", "text.type").with_args(json!({"text": "delete payment"}));
    let exec = RecordingExecutor::new();
    let out = Engine::run(&plan(Mode::Background, vec![risky.clone()]), &exec)
        .await
        .unwrap();
    assert_eq!(out.effect, ActionEffect::Refused);
    assert_eq!(
        out.receipts[0].error_code.as_deref(),
        Some("confirmation_required")
    );
    assert!(exec.ops().is_empty());
    assert_eq!(exec.resets(), vec![Some("Notes".to_string())]);

    let approved = FixedApproval::new(ConfirmDecision::Approved);
    let exec = RecordingExecutor::new();
    let out = Engine::run_with(
        &plan(Mode::Background, vec![risky.clone()]),
        &exec,
        &RunOptions::default().with_approval(&approved),
    )
    .await
    .unwrap();
    assert_eq!(out.effect, ActionEffect::Confirmed);
    assert_eq!(exec.ops(), vec!["text.type"]);
    assert_eq!(approved.calls.load(Ordering::SeqCst), 1);

    let denied = FixedApproval::new(ConfirmDecision::Denied);
    let exec = RecordingExecutor::new();
    let out = Engine::run_with(
        &plan(Mode::Background, vec![risky]),
        &exec,
        &RunOptions::default().with_approval(&denied),
    )
    .await
    .unwrap();
    assert_eq!(
        out.receipts[0].error_code.as_deref(),
        Some("confirmation_denied")
    );
    assert!(exec.ops().is_empty());

    let danger = Step::new("s0", "text.type").with_args(json!({"text": "--disable-safety"}));
    let approved = FixedApproval::new(ConfirmDecision::Approved);
    let exec = RecordingExecutor::new();
    let out = Engine::run_with(
        &plan(Mode::Background, vec![danger]),
        &exec,
        &RunOptions::default().with_approval(&approved),
    )
    .await
    .unwrap();
    assert_eq!(
        out.receipts[0].error_code.as_deref(),
        Some("blocked_safety")
    );
    assert_eq!(approved.calls.load(Ordering::SeqCst), 0);
    assert!(exec.ops().is_empty());

    let menu = Step::new("s0", "pointer.click")
        .with_target(Target::Element {
            snapshot_id: "table".into(),
            index: 2,
        })
        .with_args(json!({"option": "Delete"}));
    let exec = RecordingExecutor::new();
    let out = Engine::run(&plan(Mode::Background, vec![menu]), &exec)
        .await
        .unwrap();
    assert_eq!(
        out.receipts[0].error_code.as_deref(),
        Some("confirmation_required")
    );
    assert!(exec.ops().is_empty());
}

#[tokio::test]
async fn drive_requires_consent_and_confirmation_hook() {
    let click = Step::new("s0", "pointer.click");
    let exec = RecordingExecutor::new();
    let out = Engine::run(&plan(Mode::Drive, vec![click.clone()]), &exec)
        .await
        .unwrap();
    assert_eq!(
        out.receipts[0].error_code.as_deref(),
        Some("drive_consent_required")
    );
    assert!(exec.ops().is_empty());

    let denied_plan = FixedConsent::new(false, ConfirmDecision::Approved);
    let exec = RecordingExecutor::new();
    let out = Engine::run_with(
        &plan(Mode::Drive, vec![click.clone()]),
        &exec,
        &RunOptions::default().with_drive_consent(&denied_plan),
    )
    .await
    .unwrap();
    assert_eq!(
        out.receipts[0].error_code.as_deref(),
        Some("drive_consent_denied")
    );
    assert!(exec.ops().is_empty());

    let allow = FixedConsent::new(true, ConfirmDecision::Approved);
    let exec = RecordingExecutor::new();
    let out = Engine::run_with(
        &plan(Mode::Drive, vec![click.clone()]),
        &exec,
        &RunOptions::default().with_drive_consent(&allow),
    )
    .await
    .unwrap();
    assert_eq!(out.effect, ActionEffect::Confirmed);
    assert_eq!(exec.ops(), vec!["pointer.click"]);
    assert!(allow
        .reasons
        .lock()
        .unwrap()
        .iter()
        .any(|r| r == "drive mode step"));

    let deny_step = FixedConsent::new(true, ConfirmDecision::Denied);
    let exec = RecordingExecutor::new();
    let out = Engine::run_with(
        &plan(Mode::Drive, vec![click]),
        &exec,
        &RunOptions::default().with_drive_consent(&deny_step),
    )
    .await
    .unwrap();
    assert_eq!(
        out.receipts[0].error_code.as_deref(),
        Some("confirmation_denied")
    );
    assert!(exec.ops().is_empty());
}

#[tokio::test]
async fn dry_run_and_guide_never_dispatch_or_reset() {
    let secret = Step::new("s0", "secret.fill")
        .with_target(Target::Secret {
            site: "example.com".into(),
            account: None,
        })
        .with_args(json!({"site": "example.com"}));
    let click = Step::new("s1", "pointer.click").with_target(Target::Point {
        x: 10.0,
        y: 20.0,
        space: gd_core::CoordSpace::Px,
    });
    let exec = RecordingExecutor::new();
    let out = Engine::run(&plan(Mode::DryRun, vec![secret, click]), &exec)
        .await
        .unwrap();
    assert_eq!(out.effect, ActionEffect::Unverifiable);
    assert_eq!(out.receipts.len(), 2);
    assert!(out
        .receipts
        .iter()
        .all(|r| r.route.as_deref() == Some("dry-run")));
    assert!(exec.dispatched().is_empty());
    assert!(exec.resets().is_empty());

    let exec = RecordingExecutor::new();
    let out = Engine::run(
        &plan(
            Mode::Guide,
            vec![
                Step::new("s0", "control.say").with_args(json!({"text": "look"})),
                Step::new("s1", "overlay.draw").with_args(json!({"shape": "box"})),
                Step::new("s2", "type"),
            ],
        ),
        &exec,
    )
    .await
    .unwrap();
    assert_eq!(out.receipts.len(), 3);
    assert_eq!(out.receipts[2].error_code.as_deref(), Some("guide_refused"));
    assert_eq!(out.effect, ActionEffect::Refused);
    assert!(exec.dispatched().is_empty());
    assert!(exec.resets().is_empty());
}

#[tokio::test]
async fn app_allowlist_and_egress_hooks_refuse_before_dispatch() {
    let allow = StaticAllowlist::new(["Notes"]);
    let exec = RecordingExecutor::new();
    let out = Engine::run_with(
        &plan(Mode::Background, vec![Step::new("s0", "pointer.click")]),
        &exec,
        &RunOptions {
            app_allowlist: Some(&allow),
            ..RunOptions::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(out.effect, ActionEffect::Confirmed);

    let deny_list = StaticAllowlist::new(["Safari"]);
    let exec = RecordingExecutor::new();
    let out = Engine::run_with(
        &plan(Mode::Background, vec![Step::new("s0", "pointer.click")]),
        &exec,
        &RunOptions {
            app_allowlist: Some(&deny_list),
            ..RunOptions::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        out.receipts[0].error_code.as_deref(),
        Some("app_not_allowed")
    );
    assert!(exec.ops().is_empty());

    let target_app = Step::new("s0", "app.open").with_target(Target::App {
        app: "Terminal".into(),
    });
    let exec = RecordingExecutor::new();
    let out = Engine::run_with(
        &plan(Mode::Background, vec![target_app]),
        &exec,
        &RunOptions {
            app_allowlist: Some(&allow),
            ..RunOptions::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        out.receipts[0].error_code.as_deref(),
        Some("app_not_allowed")
    );
    assert!(exec.ops().is_empty());

    let policy = EgressPolicy::new(["allowed"], ["local"], false, false);
    let caller = Caller {
        name: "mcp".into(),
        is_mcp: true,
        is_loopback: false,
    };
    let hook = EgressHook {
        policy: &policy,
        caller: &caller,
    };
    let blocked = Step::new("s0", "task.add").with_args(json!({"provider": "blocked"}));
    let exec = RecordingExecutor::new();
    let out = Engine::run_with(
        &plan(Mode::Background, vec![blocked]),
        &exec,
        &RunOptions {
            egress: Some(hook),
            ..RunOptions::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(out.receipts[0].error_code.as_deref(), Some("egress_denied"));
    assert!(exec.ops().is_empty());

    let allowed =
        Step::new("s0", "task.add").with_args(json!({"provider": "allowed", "decider": "local"}));
    let exec = RecordingExecutor::new();
    let out = Engine::run_with(
        &plan(Mode::Background, vec![allowed]),
        &exec,
        &RunOptions {
            egress: Some(hook),
            ..RunOptions::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(out.effect, ActionEffect::Confirmed);
    assert_eq!(exec.ops(), vec!["task.add"]);
}
