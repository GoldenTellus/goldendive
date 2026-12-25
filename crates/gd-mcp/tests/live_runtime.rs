use std::sync::{Arc, Mutex};

use gd_core::{ActionPlan, AllowAllConsent, FakeExecutor, StaticAllowlist, Step};
use gd_mcp::live::{LiveRuntimeBackend, TaskPlanner};
use gd_mcp::runtime::TaskRequest;
use gd_mcp::{dispatch, CoreToolHandler, ToolError, ToolResult};
use gd_protocol::Mode;
use gd_safety::{Approval, ConfirmDecision, ConfirmRequest, EgressPolicy};
use serde_json::{json, Value};

struct FixedApproval(ConfirmDecision);

impl Approval for FixedApproval {
    fn confirm(&self, _request: &ConfirmRequest) -> ConfirmDecision {
        self.0
    }
}

#[derive(Default)]
struct RecordingPlanner {
    calls: Mutex<Vec<(String, String, bool)>>,
    plan: Mutex<Option<ActionPlan>>,
}

impl TaskPlanner for RecordingPlanner {
    fn plan(&self, request: &TaskRequest) -> Result<ActionPlan, ToolError> {
        self.calls.lock().unwrap().push((
            request.text.clone(),
            request.mode.as_str().to_string(),
            request.provider.is_some(),
        ));
        self.plan
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| ToolError::new("capability_unavailable", "no scripted plan"))
    }
}

fn call(handler: &CoreToolHandler, name: &str, args: Value) -> ToolResult {
    dispatch(handler, name, &args)
}

fn error_code(result: &ToolResult) -> &str {
    assert!(result.is_error, "expected error, got: {}", result.content);
    result.structured_content.as_ref().unwrap()["error"]["code"]
        .as_str()
        .unwrap()
}

fn planner_plan() -> ActionPlan {
    ActionPlan::new(
        "plan-task",
        Mode::DryRun,
        vec![Step::new("s1", "pointer.click").with_args(json!({"click": [5, 6]}))],
    )
    .with_app("Safari")
}

#[test]
fn act_dispatches_through_core_engine_and_safety_hooks() {
    let executor = Arc::new(FakeExecutor::new());
    let runtime = LiveRuntimeBackend::new(executor.clone());
    let handler = CoreToolHandler::new()
        .with_mode(Mode::Background)
        .with_backend(Arc::new(runtime));

    let result = call(
        &handler,
        "act",
        json!({"app": "Safari", "steps": [{"click": [10, 20]}, {"type": "hi"}]}),
    );
    assert!(!result.is_error, "{}", result.content);
    let structured = result.structured_content.unwrap();
    assert_eq!(structured["effect"], "confirmed");
    assert_eq!(structured["steps_run"], 2);
    assert_eq!(structured["receipts"].as_array().unwrap().len(), 2);
    assert_eq!(
        executor.dispatched_ops(),
        vec!["pointer.click".to_string(), "text.type".to_string()]
    );
    assert_eq!(executor.resets(), vec![Some("Safari".to_string())]);

    // Engine validation refusal surfaces as a structured refused outcome.
    let invalid = call(
        &handler,
        "act",
        json!({"app": "Safari", "steps": [{"op": "wait.duration"}]}),
    );
    assert!(!invalid.is_error);
    let structured = invalid.structured_content.unwrap();
    assert_eq!(structured["effect"], "refused");
    assert_eq!(structured["receipts"][0]["error_code"], "invalid_args");

    // Confirmation policy: no approval hook -> refusal, nothing dispatched.
    let executor = Arc::new(FakeExecutor::new());
    let runtime = LiveRuntimeBackend::new(executor.clone());
    let handler = CoreToolHandler::new()
        .with_mode(Mode::Background)
        .with_backend(Arc::new(runtime));
    let risky = call(
        &handler,
        "act",
        json!({"app": "Safari", "steps": [{"type": "delete payment"}]}),
    );
    assert!(!risky.is_error);
    let structured = risky.structured_content.unwrap();
    assert_eq!(structured["effect"], "refused");
    assert_eq!(
        structured["receipts"][0]["error_code"],
        "confirmation_required"
    );
    assert!(executor.dispatched_ops().is_empty());

    // Approved confirmation dispatches; denied confirmation does not.
    let executor = Arc::new(FakeExecutor::new());
    let runtime = LiveRuntimeBackend::new(executor.clone())
        .with_approval(Arc::new(FixedApproval(ConfirmDecision::Approved)));
    let handler = CoreToolHandler::new()
        .with_mode(Mode::Background)
        .with_backend(Arc::new(runtime));
    let approved = call(
        &handler,
        "act",
        json!({"app": "Safari", "steps": [{"type": "delete payment"}]}),
    );
    assert!(!approved.is_error);
    assert_eq!(approved.structured_content.unwrap()["effect"], "confirmed");
    assert_eq!(executor.dispatched_ops(), vec!["text.type".to_string()]);

    let executor = Arc::new(FakeExecutor::new());
    let runtime = LiveRuntimeBackend::new(executor.clone())
        .with_approval(Arc::new(FixedApproval(ConfirmDecision::Denied)));
    let handler = CoreToolHandler::new()
        .with_mode(Mode::Background)
        .with_backend(Arc::new(runtime));
    let denied = call(
        &handler,
        "act",
        json!({"app": "Safari", "steps": [{"type": "delete payment"}]}),
    );
    assert_eq!(denied.structured_content.unwrap()["effect"], "refused");
    assert!(executor.dispatched_ops().is_empty());

    // Hard deny is never confirmed even with an approving hook.
    let executor = Arc::new(FakeExecutor::new());
    let runtime = LiveRuntimeBackend::new(executor.clone())
        .with_approval(Arc::new(FixedApproval(ConfirmDecision::Approved)));
    let handler = CoreToolHandler::new()
        .with_mode(Mode::Background)
        .with_backend(Arc::new(runtime));
    let danger = call(
        &handler,
        "act",
        json!({"app": "Safari", "steps": [{"type": "--disable-safety"}]}),
    );
    let structured = danger.structured_content.unwrap();
    assert_eq!(structured["effect"], "refused");
    assert_eq!(structured["receipts"][0]["error_code"], "blocked_safety");
    assert!(executor.dispatched_ops().is_empty());
}

#[test]
fn drive_mode_requires_consent_hook() {
    let executor = Arc::new(FakeExecutor::new());
    let runtime = LiveRuntimeBackend::new(executor.clone());
    let handler = CoreToolHandler::new()
        .with_mode(Mode::Drive)
        .with_backend(Arc::new(runtime));
    let refused = call(
        &handler,
        "act",
        json!({"app": "Safari", "steps": [{"click": [1, 2]}]}),
    );
    assert!(!refused.is_error);
    let structured = refused.structured_content.unwrap();
    assert_eq!(structured["effect"], "refused");
    assert_eq!(
        structured["receipts"][0]["error_code"],
        "drive_consent_required"
    );
    assert!(executor.dispatched_ops().is_empty());

    let runtime =
        LiveRuntimeBackend::new(executor.clone()).with_drive_consent(Arc::new(AllowAllConsent));
    let handler = CoreToolHandler::new()
        .with_mode(Mode::Drive)
        .with_backend(Arc::new(runtime));
    let granted = call(
        &handler,
        "act",
        json!({"app": "Safari", "steps": [{"click": [1, 2]}]}),
    );
    assert!(!granted.is_error);
    assert_eq!(granted.structured_content.unwrap()["effect"], "confirmed");
    assert_eq!(executor.dispatched_ops(), vec!["pointer.click".to_string()]);
}

#[test]
fn app_allowlist_blocks_unlisted_apps() {
    let executor = Arc::new(FakeExecutor::new());
    let runtime = LiveRuntimeBackend::new(executor.clone())
        .with_app_allowlist(Arc::new(StaticAllowlist::new(["Safari"])));
    let handler = CoreToolHandler::new()
        .with_mode(Mode::Background)
        .with_backend(Arc::new(runtime));
    let blocked = call(
        &handler,
        "act",
        json!({"app": "Notes", "steps": [{"type": "hi"}]}),
    );
    assert!(!blocked.is_error);
    let structured = blocked.structured_content.unwrap();
    assert_eq!(structured["effect"], "refused");
    assert_eq!(structured["receipts"][0]["error_code"], "app_not_allowed");
    assert!(executor.dispatched_ops().is_empty());
}

#[test]
fn act_together_runs_group_through_core_engine() {
    let executor = Arc::new(FakeExecutor::new());
    let runtime = LiveRuntimeBackend::new(executor.clone());
    let handler = CoreToolHandler::new()
        .with_mode(Mode::Background)
        .with_backend(Arc::new(runtime));
    let result = call(
        &handler,
        "act_together",
        json!({"plans": [
            {"cursor": "left", "app": "Safari", "steps": [{"click": [1, 2]}]},
            {"cursor": "right", "app": "Notes", "steps": [{"type": "hi"}]}
        ]}),
    );
    assert!(!result.is_error, "{}", result.content);
    let structured = result.structured_content.unwrap();
    assert_eq!(structured["effect"], "confirmed");
    assert!(structured["failed"].as_array().unwrap().is_empty());
    assert_eq!(structured["plans"]["left"]["status"], "completed");
    assert_eq!(structured["plans"]["right"]["status"], "completed");
    assert_eq!(structured["plans"]["left"]["steps_run"], 1);
    assert_eq!(structured["plans"]["right"]["effect"], "confirmed");
    let mut ops = executor.dispatched_ops();
    ops.sort();
    assert_eq!(
        ops,
        vec!["pointer.click".to_string(), "text.type".to_string()]
    );
}

#[test]
fn run_task_requires_planner_and_dispatches_when_wired() {
    let executor = Arc::new(FakeExecutor::new());
    let runtime = LiveRuntimeBackend::new(executor.clone());
    let handler = CoreToolHandler::new()
        .with_mode(Mode::Background)
        .with_backend(Arc::new(runtime));
    let unavailable = call(&handler, "run_task", json!({"text": "open settings"}));
    assert_eq!(error_code(&unavailable), "capability_unavailable");

    let planner = Arc::new(RecordingPlanner {
        calls: Mutex::new(Vec::new()),
        plan: Mutex::new(Some(planner_plan())),
    });
    let runtime = LiveRuntimeBackend::new(executor.clone()).with_planner(planner.clone());
    let handler = CoreToolHandler::new()
        .with_mode(Mode::Background)
        .with_egress(EgressPolicy::new(
            ["openai"],
            Vec::<String>::new(),
            false,
            false,
        ))
        .with_backend(Arc::new(runtime));
    let result = call(
        &handler,
        "run_task",
        json!({"text": "open settings", "provider": "openai"}),
    );
    assert!(!result.is_error, "{}", result.content);
    let structured = result.structured_content.unwrap();
    assert_eq!(structured["status"], "done");
    let id = structured["id"].as_str().unwrap().to_string();
    assert_eq!(structured["result"]["effect"], "confirmed");
    assert_eq!(executor.dispatched_ops(), vec!["pointer.click".to_string()]);
    let calls = planner.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "open settings");
    assert_eq!(calls[0].1, "background");
    assert!(calls[0].2);

    let status = call(&handler, "task_status", json!({"id": id}));
    assert!(!status.is_error);
    assert_eq!(status.structured_content.unwrap()["task_id"], id.as_str());
    let waited = call(&handler, "wait_task", json!({"id": id, "timeout_s": 1}));
    assert!(!waited.is_error);
    let tasks = call(&handler, "tasks", json!({}));
    assert!(!tasks.is_error);
    assert_eq!(tasks.structured_content.unwrap()["count"], 1);
    let missing = call(&handler, "task_status", json!({"id": "nope"}));
    assert_eq!(error_code(&missing), "task_not_found");

    // Planner producing a mutating risky step still goes through SafetyGate.
    let planner = Arc::new(RecordingPlanner {
        calls: Mutex::new(Vec::new()),
        plan: Mutex::new(Some(
            ActionPlan::new(
                "risky",
                Mode::Background,
                vec![Step::new("s1", "text.type").with_args(json!({"text": "delete payment"}))],
            )
            .with_app("Safari"),
        )),
    });
    let executor = Arc::new(FakeExecutor::new());
    let runtime = LiveRuntimeBackend::new(executor.clone()).with_planner(planner);
    let handler = CoreToolHandler::new()
        .with_mode(Mode::Background)
        .with_backend(Arc::new(runtime));
    let refused = call(&handler, "run_task", json!({"text": "risky"}));
    assert!(!refused.is_error);
    let structured = refused.structured_content.unwrap();
    assert_eq!(structured["status"], "error");
    assert_eq!(structured["result"]["effect"], "refused");
    assert!(executor.dispatched_ops().is_empty());
}

#[test]
fn live_backend_reports_unavailable_capabilities_honestly() {
    let executor = Arc::new(FakeExecutor::new());
    executor.set_observe_text("hello from fake");
    let runtime = LiveRuntimeBackend::new(executor.clone());
    let handler = CoreToolHandler::new().with_backend(Arc::new(runtime));

    let status = call(&handler, "status", json!({}));
    assert!(!status.is_error);
    assert_eq!(status.structured_content.unwrap()["readiness"], "ready");

    let observe = call(&handler, "observe", json!({"app": "Safari"}));
    assert!(!observe.is_error);
    assert_eq!(
        observe.structured_content.unwrap()["text"],
        "hello from fake"
    );

    for (name, args, code) in [
        (
            "observe",
            json!({"app": "Safari", "screenshot": true}),
            "unsupported",
        ),
        (
            "observe",
            json!({"app": "Safari", "ocr": true}),
            "unsupported",
        ),
        (
            "point",
            json!({"instruction": "the button"}),
            "capability_unavailable",
        ),
        (
            "decide",
            json!({"questions": [{"name": "ok"}]}),
            "capability_unavailable",
        ),
        (
            "execute_action",
            json!({"action_id": "core.appearance"}),
            "capability_unavailable",
        ),
    ] {
        let result = call(&handler, name, args);
        assert_eq!(error_code(&result), code, "{name}");
    }
    assert_eq!(
        call(&handler, "stop", json!({})).content,
        "no active task to stop"
    );
    let mode = call(&handler, "set_mode", json!({"mode": "guide"}));
    assert!(!mode.is_error);
    assert_eq!(mode.structured_content.unwrap()["mode"], "guide");
}

#[test]
fn live_runtime_observation_and_planner_counts_are_bounded() {
    // Verify task history/ops through the live runtime with a second task.
    let planner = Arc::new(RecordingPlanner {
        calls: Mutex::new(Vec::new()),
        plan: Mutex::new(Some(planner_plan())),
    });
    let executor = Arc::new(FakeExecutor::new());
    let runtime = LiveRuntimeBackend::new(executor.clone()).with_planner(planner);
    let handler = CoreToolHandler::new()
        .with_mode(Mode::Background)
        .with_backend(Arc::new(runtime));
    for _ in 0..2 {
        let result = call(&handler, "run_task", json!({"text": "task"}));
        assert!(!result.is_error, "{}", result.content);
    }
    let tasks = call(&handler, "tasks", json!({}));
    assert_eq!(tasks.structured_content.unwrap()["count"], 2);
    assert_eq!(executor.dispatched_ops().len(), 2);
}
