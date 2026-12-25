mod common;

use common::{helper_service, request, FakeHelper};
use goldendive_desktop_lib::session::TaskState;

#[test]
fn background_safety_confirm_suspends_then_allow_executes_once() {
    let helper = FakeHelper::start("allow");
    let service = helper_service(&helper, None);
    let pending = service
        .submit_task(request("type \"send password\"", "background"))
        .expect("task should suspend");
    assert_eq!(pending.status, TaskState::Running);
    assert_eq!(pending.mode, "background");
    let approval = pending.pending.expect("pending approval");
    assert_eq!(approval.name, "type_text");
    assert!(
        approval.reason.contains("risk") || approval.reason.contains("dangerous"),
        "reason={}",
        approval.reason
    );
    assert!(!approval.drive_consent);
    assert!(approval.remaining_ms > 0 || approval.approval_seconds > 0);
    let pending_json = serde_json::to_string(&approval).expect("serialize pending");
    assert!(!pending_json.contains("send password"));
    assert!(!pending_json.contains("password"));

    // Approval pending: helper has only been probed, never dispatched.
    assert_eq!(helper.ops(), vec!["health"]);
    let listed = service
        .list_pending_approval()
        .expect("list pending")
        .expect("some");
    assert_eq!(listed.approval_id, approval.approval_id);
    let status = service.session_status();
    assert_eq!(status.state, "waiting_approval");
    assert_eq!(
        status.active_task_id.as_deref(),
        Some(pending.task_id.as_str())
    );
    assert!(status.approval.pending);
    assert_eq!(
        status.approval.approval_id.as_deref(),
        Some(approval.approval_id.as_str())
    );

    let done = service
        .approve_task(&approval.approval_id, true)
        .expect("approve allow");
    assert_eq!(done.status, TaskState::Done);
    assert!(done.pending.is_none());
    assert_eq!(done.steps.len(), 1);
    assert_eq!(done.receipts.len(), 1);
    assert_eq!(done.receipts[0].effect, "confirmed");
    assert_eq!(done.steps[0].tool, "type_text");
    assert!(helper.ops().contains(&"type".to_string()));
    assert!(service.list_pending_approval().expect("pending").is_none());
    assert_eq!(service.session_status().state, "ready");

    let history = service.task_history().expect("history");
    assert_eq!(history.entries[0].task_id, pending.task_id);
    assert_eq!(history.entries[0].status, TaskState::Done);
    assert!(!serde_json::to_string(&history)
        .unwrap()
        .contains("send password"));
}

#[test]
fn background_safety_confirm_deny_never_dispatches_and_records_error() {
    let helper = FakeHelper::start("deny");
    let service = helper_service(&helper, None);
    let pending = service
        .submit_task(request("type \"send password\"", "background"))
        .expect("suspend");
    let approval = pending.pending.clone().expect("pending");
    assert_eq!(helper.ops(), vec!["health"]);

    let denied = service
        .approve_task(&approval.approval_id, false)
        .expect("deny should return a task");
    assert_eq!(denied.status, TaskState::Error);
    let error = denied.error.expect("error");
    assert_eq!(error.code, "confirmation_denied");
    assert!(denied.pending.is_none());
    assert_eq!(helper.ops(), vec!["health"]);
    let history = service.task_history().expect("history");
    assert_eq!(history.entries[0].status, TaskState::Error);
    assert_eq!(
        history.entries[0].error_code.as_deref(),
        Some("confirmation_denied")
    );
}

#[test]
fn stop_pending_task_marks_stopped_and_clears_approval() {
    let helper = FakeHelper::start("stop");
    let service = helper_service(&helper, None);
    let pending = service
        .submit_task(request("press cmd+q", "background"))
        .expect("suspend on quit shortcut");
    let task_id = pending.task_id.clone();
    assert!(pending.pending.is_some());
    assert_eq!(helper.ops(), vec!["health"]);

    let stopped = service
        .stop_task(Some(task_id.clone()))
        .expect("stop pending task");
    assert!(stopped.stopped);
    let task = stopped.task.expect("task");
    assert_eq!(task.task_id, task_id);
    assert_eq!(task.status, TaskState::Stopped);
    assert!(task.pending.is_none());
    assert_eq!(helper.ops(), vec!["health"]);
    assert!(service.list_pending_approval().expect("pending").is_none());
    assert_eq!(service.session_status().state, "ready");
    let history = service.task_history().expect("history");
    assert_eq!(history.entries[0].status, TaskState::Stopped);

    // Stopping when nothing is active is honest (stopped=false), not a fake stop.
    let idle = service.stop_task(None).expect("idle stop");
    assert!(!idle.stopped);
    assert_eq!(idle.task.expect("last task").status, TaskState::Stopped);
    let missing = service
        .stop_task(Some("task-unknown".into()))
        .expect_err("unknown task stop");
    assert_eq!(missing.status, 404);
}

#[test]
fn drive_requires_explicit_consent_and_confirmation() {
    let helper = FakeHelper::start("drive");
    let service = helper_service(&helper, None);
    let mut without_consent = request("click 10 20", "drive");
    without_consent.drive_consent = Some(false);
    let error = service
        .submit_task(without_consent)
        .expect_err("drive needs explicit consent");
    assert_eq!(error.status, 400);
    assert_eq!(error.code, "drive_consent_required");
    assert!(service.task_history().expect("history").entries.is_empty());
    assert_eq!(helper.ops(), Vec::<String>::new());

    let mut with_consent = request("click 10 20", "drive");
    with_consent.drive_consent = Some(true);
    let pending = service.submit_task(with_consent).expect("drive pending");
    assert_eq!(pending.status, TaskState::Running);
    let approval = pending.pending.expect("drive approval");
    assert_eq!(approval.name, "drive_consent");
    assert!(approval.drive_consent);
    assert!(helper.ops().contains(&"health".to_string()));
    assert!(!helper.ops().contains(&"click".to_string()));

    let denied = service
        .approve_task(&approval.approval_id, false)
        .expect("deny drive");
    assert_eq!(denied.status, TaskState::Error);
    assert_eq!(denied.error.expect("error").code, "drive_consent_denied");
    assert!(!helper.ops().contains(&"click".to_string()));

    let mut allow = request("click 10 20", "drive");
    allow.drive_consent = Some(true);
    let pending = service.submit_task(allow).expect("drive pending 2");
    let approval = pending.pending.expect("approval 2");
    let done = service
        .approve_task(&approval.approval_id, true)
        .expect("allow drive");
    assert_eq!(done.status, TaskState::Done);
    assert_eq!(done.steps[0].tool, "click");
    assert_eq!(done.receipts[0].effect, "confirmed");
    assert!(helper.ops().contains(&"click".to_string()));
}
