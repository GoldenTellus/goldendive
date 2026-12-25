mod common;

use common::{executor_service, helper_service, request, FakeHelper};
use goldendive_desktop_lib::session::{SessionService, TaskState};

#[test]
fn session_status_reports_live_helper_and_ready_state() {
    let helper = FakeHelper::start("status");
    let service = helper_service(&helper, None);
    let status = service.session_status();
    assert_eq!(status.state, "ready");
    assert!(!status.simulated);
    assert!(status.live_probe);
    assert!(status.helper_available);
    assert_eq!(status.helper.state, "ok");
    assert_eq!(status.helper.code, "ok");
    assert_eq!(status.socket_path, helper.path().display().to_string());
    assert_eq!(status.mode, "dry-run");
    assert_eq!(status.default_mode, "dry-run");
    assert_eq!(status.modes, vec!["dry-run", "background", "drive"]);
    assert_eq!(status.queue.max_concurrent, 1);
    assert_eq!(status.queue.active, 0);
    assert_eq!(status.queue.history_count, 0);
    assert!(!status.queue.persisted);
    assert!(!status.approval.pending);
    assert!(status
        .limitations
        .iter()
        .any(|item| item.to_lowercase().contains("dry-run")));
    assert!(status.detail.contains("session ready"));
    assert_eq!(helper.ops(), vec!["health"]);
}

#[test]
fn dry_run_submit_records_steps_receipts_and_history_without_dispatch() {
    let helper = FakeHelper::start("dryrun");
    let service = helper_service(&helper, None);
    let task = service
        .submit_task(request("click 10 20\ntype \"hello\"", "dry-run"))
        .expect("dry run submit");
    assert_eq!(task.status, TaskState::Done);
    assert_eq!(task.mode, "dry-run");
    assert_eq!(task.steps.len(), 2);
    assert_eq!(task.steps[0].tool, "click");
    assert_eq!(task.steps[1].tool, "type_text");
    assert_eq!(task.receipts.len(), 2);
    assert_eq!(task.receipts[0].effect, "unverifiable");
    assert_eq!(task.receipts[0].route.as_deref(), Some("dry-run"));
    assert_eq!(task.error, None);
    assert!(!task.simulated);
    assert_eq!(task.steps_total, 2);
    assert!(task.summary.contains("dry-run"));
    assert!(task.summary.contains("click, type_text"));

    let history = service.task_history().expect("history");
    assert_eq!(history.count, 1);
    assert_eq!(history.entries[0].task_id, task.task_id);
    assert_eq!(history.entries[0].status, TaskState::Done);
    assert_eq!(history.entries[0].effect.as_deref(), Some("unverifiable"));
    assert!(!history.simulated);

    let status = service.session_status();
    assert_eq!(status.queue.history_count, 1);
    assert!(status.active_task_id.is_none());

    // Dry-run must not dispatch click/type/reset through the helper socket.
    assert!(helper.ops().iter().all(|op| op == "health"));
    assert!(!helper.ops().is_empty());
}

#[test]
fn background_submit_dispatches_via_helper_socket_and_records_receipts() {
    let helper = FakeHelper::start("background");
    let service = helper_service(&helper, None);
    let task = service
        .submit_task(request("click 10 20\ntype \"hello\"", "background"))
        .expect("background submit");
    assert_eq!(task.status, TaskState::Done);
    assert_eq!(task.mode, "background");
    assert_eq!(task.steps.len(), 2);
    assert_eq!(task.steps[0].effect.as_deref(), Some("confirmed"));
    assert_eq!(task.steps[1].effect.as_deref(), Some("confirmed"));
    assert_eq!(task.receipts.len(), 2);
    assert_eq!(task.receipts[0].route.as_deref(), Some("ax"));
    assert_eq!(task.error, None);

    let ops = helper.ops();
    assert!(ops.contains(&"health".to_string()));
    assert!(ops.contains(&"click".to_string()));
    assert!(ops.contains(&"type".to_string()));
    assert!(ops.contains(&"reset".to_string()));

    let history = service.task_history().expect("history");
    assert_eq!(history.entries[0].status, TaskState::Done);
    assert_eq!(history.entries[0].mode, "background");
}

#[test]
fn injected_fake_executor_never_touches_os_and_matches_selected_mode() {
    let (executor, service) = executor_service();
    let status = service.session_status();
    assert_eq!(status.state, "ready");
    assert!(status.helper_available);
    assert_eq!(status.helper.code, "test_double");
    assert!(status.helper.simulated);
    assert!(!status.live_probe);

    let dry = service
        .submit_task(request("click 10 20", "dry-run"))
        .expect("dry run");
    assert_eq!(dry.status, TaskState::Done);
    assert!(executor.dispatched_ops().is_empty());

    let background = service
        .submit_task(request("click 10 20", "background"))
        .expect("background");
    assert_eq!(background.status, TaskState::Done);
    assert_eq!(background.steps[0].effect.as_deref(), Some("confirmed"));
    assert_eq!(executor.dispatched_ops(), vec!["pointer.click"]);
    assert_eq!(service.task_history().expect("history").count, 2);
}

#[test]
fn helper_unavailable_returns_structured_503_and_no_fake_task() {
    let missing = std::path::PathBuf::from("/tmp/gd-ds-missing-never-created.sock");
    let service = SessionService::from_helper_socket(Some(missing), None);
    let status = service.session_status();
    assert_eq!(status.state, "helper_unavailable");
    assert!(!status.helper_available);
    assert!(!status.helper.available);
    assert!(status.live_probe);
    assert!(!status.simulated);

    let error = service
        .submit_task(request("click 10 20", "dry-run"))
        .expect_err("helper unavailable must fail");
    assert_eq!(error.status, 503);
    assert_eq!(error.code, "helper_unavailable");
    assert!(!error.message.is_empty());
    assert!(service.task_history().expect("history").entries.is_empty());
    assert!(service.task_status(None).expect("status").is_none());
}

#[test]
fn task_status_is_unknown_404_and_session_state_serializes_camel_case() {
    let helper = FakeHelper::start("event");
    let service = helper_service(&helper, None);
    let error = service
        .task_status(Some("task-does-not-exist".into()))
        .expect_err("unknown task");
    assert_eq!(error.status, 404);
    assert_eq!(error.code, "task_not_found");
    let task = service
        .submit_task(request("inspect 0 0 100 100", "dry-run"))
        .expect("submit");
    let state = service.session_state();
    assert_eq!(
        state.current_task.as_ref().map(|task| &task.task_id),
        Some(&task.task_id)
    );
    assert_eq!(state.history.len(), 1);
    let value = serde_json::to_value(&state).expect("serialize event");
    assert_eq!(value["status"]["activeTaskId"], serde_json::Value::Null);
    assert_eq!(value["currentTask"]["taskId"], task.task_id.as_str());
    assert_eq!(value["currentTask"]["steps"][0]["tool"], "observe");
    assert_eq!(value["status"]["queue"]["historyCount"], 1);
}

#[test]
fn task_history_is_bounded_and_oldest_entries_are_pruned() {
    let helper = FakeHelper::start("bounded");
    let service = helper_service(&helper, None);
    for index in 0..35 {
        let task = service
            .submit_task(request("click 10 20", "dry-run"))
            .unwrap_or_else(|error| panic!("task {index}: {error}"));
        assert_eq!(task.status, TaskState::Done);
    }
    let history = service.task_history().expect("history");
    assert_eq!(history.limit, 32);
    assert_eq!(history.count, 32);
    assert_eq!(history.entries.len(), 32);
    assert_eq!(history.entries[0].task_id, "task-35");
    assert!(history
        .entries
        .iter()
        .all(|entry| entry.task_id != "task-1"));
    let error = service
        .task_status(Some("task-1".into()))
        .expect_err("pruned task");
    assert_eq!(error.status, 404);
    assert!(helper.ops().iter().all(|op| op == "health"));
}
