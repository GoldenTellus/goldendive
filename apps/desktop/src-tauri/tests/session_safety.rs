mod common;

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use common::{default_response, helper_service, request, FakeHelper};
use goldendive_desktop_lib::session::{SubmitTaskRequest, TaskState};
use serde_json::{json, Value};

#[test]
fn invalid_requests_are_400_or_503_without_creating_tasks() {
    let helper = FakeHelper::start("invalid");
    let service = helper_service(&helper, None);
    let cases: Vec<(SubmitTaskRequest, u16, &str)> = vec![
        (
            SubmitTaskRequest {
                instruction: "   ".into(),
                apps: Some(vec!["Safari".into()]),
                mode: Some("dry-run".into()),
                ..SubmitTaskRequest::default()
            },
            400,
            "invalid_args",
        ),
        (request("click 10 20", "guide"), 400, "invalid_args"),
        (
            SubmitTaskRequest {
                max_turns: Some(0),
                ..request("click 10 20", "dry-run")
            },
            400,
            "invalid_args",
        ),
        (
            SubmitTaskRequest {
                max_seconds: Some(9),
                ..request("click 10 20", "dry-run")
            },
            400,
            "invalid_args",
        ),
        (
            SubmitTaskRequest {
                apps: Some(Vec::new()),
                ..request("click 10 20", "dry-run")
            },
            400,
            "invalid_args",
        ),
        (
            SubmitTaskRequest {
                approve: Some("all".into()),
                ..request("click 10 20", "dry-run")
            },
            400,
            "invalid_args",
        ),
        (request("click 10", "dry-run"), 400, "invalid_args"),
        (request("drag 1 2 3 4", "dry-run"), 400, "invalid_args"),
        (
            request("please click the button", "dry-run"),
            503,
            "planner_unavailable",
        ),
    ];
    for (case, status, code) in cases {
        let error = service.submit_task(case.clone()).expect_err("invalid case");
        assert_eq!(
            (error.status, error.code.as_str()),
            (status, code),
            "{case:?}"
        );
    }
    assert!(service.task_history().expect("history").entries.is_empty());
    assert!(helper.ops().iter().all(|op| op == "health"));
    assert_eq!(
        helper.ops().len(),
        3,
        "only line-DSL cases probe before planning"
    );
}

#[test]
fn redaction_strips_helper_token_typed_text_and_key_patterns() {
    let helper = FakeHelper::start_with("redact", |request: &Value| {
        let id = request.get("id").cloned().unwrap_or(json!(1));
        let op = request.get("op").and_then(Value::as_str).unwrap_or("");
        if op == "type" {
            let auth = request
                .get("auth")
                .and_then(Value::as_str)
                .unwrap_or("no-token");
            return json!({
                "id": id,
                "ok": true,
                "effect": "confirmed",
                "route": "ax",
                "evidence": format!("echo {auth} sk-live-abcdef123456"),
            });
        }
        default_response(request)
    });
    let token = "tok-super-secret-value";
    let service = helper_service(&helper, Some(token));
    let secret_instruction = "type \"sk-live-abcdef123456\"";
    let task = service
        .submit_task(request(secret_instruction, "background"))
        .expect("background type redaction");
    let task_json = serde_json::to_string(&task).expect("task json");
    assert!(!task_json.contains(token), "{task_json}");
    assert!(!task_json.contains("sk-live-abcdef123456"), "{task_json}");
    assert!(task_json.contains("[REDACTED]"), "{task_json}");
    let history_json = serde_json::to_string(&service.task_history().expect("history")).unwrap();
    assert!(!history_json.contains(token));
    assert!(!history_json.contains("sk-live-abcdef123456"));
    assert!(!history_json.contains("type \\\""));
    let status_json = serde_json::to_string(&service.session_status()).unwrap();
    assert!(!status_json.contains(token));
    assert!(!status_json.contains("sk-live-abcdef123456"));
}

#[test]
fn redaction_applies_to_pending_metadata_and_helper_failure_errors() {
    let failing = FakeHelper::start_with("redact-fail", |request: &Value| {
        let id = request.get("id").cloned().unwrap_or(json!(1));
        let op = request.get("op").and_then(Value::as_str).unwrap_or("");
        if op == "type" {
            let auth = request.get("auth").and_then(Value::as_str).unwrap_or("");
            return json!({
                "id": id,
                "ok": false,
                "code": "failed",
                "error": format!("failed with {auth} and sk-live-abcdef123456"),
            });
        }
        default_response(request)
    });
    let token = "tok-super-secret-value";
    let service = helper_service(&failing, Some(token));
    let error = service
        .submit_task(request("type \"sk-live-abcdef123456\"", "background"))
        .expect_err("helper failure");
    assert_eq!(error.status, 503);
    assert_eq!(error.code, "helper_failed");
    assert!(!error.message.contains(token), "{}", error.message);
    assert!(
        !error.message.contains("sk-live-abcdef123456"),
        "{}",
        error.message
    );
    assert!(error.message.contains("[REDACTED]"), "{}", error.message);

    let helper = FakeHelper::start("redact-pending");
    let service = helper_service(&helper, Some(token));
    let pending = service
        .submit_task(request(
            "type \"send password sk-live-abcdef123456\"",
            "background",
        ))
        .expect("pending");
    let json = serde_json::to_string(&pending).expect("pending json");
    assert!(!json.contains(token));
    assert!(!json.contains("sk-live-abcdef123456"));
    assert!(!json.contains("send password"));
    let approval = pending.pending.expect("approval");
    let denied = service
        .approve_task(&approval.approval_id, false)
        .expect("deny");
    let json = serde_json::to_string(&denied).expect("denied json");
    assert!(!json.contains("sk-live-abcdef123456"));
    assert!(!json.contains("send password"));
}

#[test]
fn stop_cancels_running_background_task_cooperatively() {
    let helper = FakeHelper::start_with("stop-running", |request: &Value| {
        let op = request.get("op").and_then(Value::as_str).unwrap_or("");
        if op == "click" {
            thread::sleep(Duration::from_millis(150));
        }
        default_response(request)
    });
    let service = Arc::new(helper_service(&helper, None));
    let submit_service = service.clone();
    let handle = thread::spawn(move || {
        submit_service.submit_task(request("click 10 20\nclick 30 40", "background"))
    });
    // Wait until the first click is actually in flight at the helper before
    // stopping; a fixed sleep flakes on slow CI runners.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !helper.ops().iter().any(|op| op == "click") {
        assert!(
            std::time::Instant::now() < deadline,
            "first click was never dispatched to the helper"
        );
        thread::sleep(Duration::from_millis(5));
    }
    let stopped = service.stop_task(None).expect("stop running task");
    let task = handle.join().expect("join submit").expect("submit result");
    assert_eq!(task.status, TaskState::Stopped);
    assert!(task.pending.is_none());
    assert!(stopped.stopped);
    assert_eq!(stopped.task.expect("stop task").status, TaskState::Stopped);
    assert_eq!(
        helper.ops().iter().filter(|op| *op == "click").count(),
        1,
        "second click must not run after cancellation"
    );
    assert_eq!(service.session_status().state, "ready");
    assert_eq!(
        service.task_history().expect("history").entries[0].status,
        TaskState::Stopped
    );
}

#[test]
fn open_app_is_dry_run_in_dry_run_and_dispatches_open_in_background() {
    let helper = FakeHelper::start_with("open-app", |request: &Value| {
        if request.get("op").and_then(Value::as_str) == Some("open") {
            let id = request.get("id").cloned().unwrap_or(json!(1));
            return json!({
                "id": id,
                "ok": true,
                "opened": true,
                "kind": "app",
                "target": request.get("target").cloned().unwrap_or(json!("")),
            });
        }
        default_response(request)
    });
    let service = helper_service(&helper, None);
    let dry = service
        .submit_task(request("open \"Safari\"", "dry-run"))
        .expect("dry-run accepts open");
    assert_eq!(dry.status, TaskState::Done);
    assert_eq!(dry.steps[0].tool, "open_app");
    assert_eq!(dry.receipts[0].route.as_deref(), Some("dry-run"));
    assert!(helper.ops().iter().all(|op| op == "health"));

    let background = service
        .submit_task(request("open \"Safari\"", "background"))
        .expect("background open dispatches through the helper");
    assert_eq!(background.status, TaskState::Done);
    assert_eq!(background.steps[0].tool, "open_app");
    assert_eq!(background.steps[0].effect.as_deref(), Some("unverifiable"));
    assert_eq!(background.error, None);
    assert!(helper.ops().contains(&"open".to_string()));
    let open_request = helper
        .requests()
        .into_iter()
        .find(|request| request.get("op").and_then(Value::as_str) == Some("open"))
        .expect("open request recorded");
    assert_eq!(open_request["target"], "Safari");
}
