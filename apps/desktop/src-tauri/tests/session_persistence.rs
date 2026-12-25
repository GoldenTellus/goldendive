use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use gd_agent::{TaskStatus, TaskStore};
use gd_core::FakeExecutor;
use goldendive_desktop_lib::session::{SessionService, SubmitTaskRequest, TaskState};

static NEXT: AtomicU64 = AtomicU64::new(1);

fn temp_store_path(label: &str) -> PathBuf {
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "gd-desktop-persist-{}-{label}-{id}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir.join("tasks.sqlite")
}

fn request(instruction: &str) -> SubmitTaskRequest {
    SubmitTaskRequest {
        instruction: instruction.into(),
        apps: Some(vec!["Safari".into()]),
        mode: Some("dry-run".into()),
        ..Default::default()
    }
}

#[test]
fn terminal_tasks_persist_history_and_task_ids_continue_after_restart() {
    let path = temp_store_path("restart");
    let store1 = Arc::new(TaskStore::open_with_session(&path, "desktop").unwrap());
    let service1 = SessionService::from_executor(Arc::new(FakeExecutor::new()))
        .with_task_store(store1.clone());
    let status = service1.session_status();
    assert!(status.queue.persisted);

    let first = service1.submit_task(request("click 10 20")).unwrap();
    assert_eq!(first.task_id, "task-1");
    assert_eq!(first.status, TaskState::Done);
    assert_eq!(store1.get(1).unwrap().unwrap().status, TaskStatus::Done);
    let rows = store1.history(Some("session_task"), 10).unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].text.contains("\"taskId\":\"task-1\""));
    assert!(!rows[0].text.contains("click 10 20"));

    drop(service1);
    drop(store1);

    let store2 = Arc::new(TaskStore::open_with_session(&path, "desktop").unwrap());
    let service2 = SessionService::from_executor(Arc::new(FakeExecutor::new()))
        .with_task_store(store2.clone());
    let hydrated = service2.task_history().unwrap();
    assert_eq!(hydrated.count, 1);
    assert_eq!(hydrated.entries[0].task_id, "task-1");
    assert_eq!(hydrated.entries[0].status, TaskState::Done);
    assert_eq!(service2.session_status().history_count, 1);

    let second = service2.submit_task(request("click 5 6")).unwrap();
    assert_eq!(second.task_id, "task-2");
    assert_eq!(store2.get(2).unwrap().unwrap().status, TaskStatus::Done);
    let history = service2.task_history().unwrap();
    assert_eq!(history.count, 2);
    assert_eq!(history.entries[0].task_id, "task-2");
    assert_eq!(history.entries[1].task_id, "task-1");
    assert_eq!(store2.max_task_id().unwrap(), 2);
}

#[test]
fn preexisting_task_rows_seed_next_control_plane_id() {
    let path = temp_store_path("seed");
    let store = Arc::new(TaskStore::open_with_session(&path, "desktop").unwrap());
    let old_one = store.add("old-1", false).unwrap();
    let old_two = store.add("old-2", false).unwrap();
    store.done(old_one.id).unwrap();
    store.done(old_two.id).unwrap();
    assert_eq!(store.max_task_id().unwrap(), 2);

    let service =
        SessionService::from_executor(Arc::new(FakeExecutor::new())).with_task_store(store.clone());
    let task = service.submit_task(request("click 1 2")).unwrap();
    assert_eq!(task.task_id, "task-3");
    assert_eq!(store.get(3).unwrap().unwrap().status, TaskStatus::Done);
    assert_eq!(service.task_history().unwrap().count, 1);
}

#[test]
fn service_without_store_keeps_in_memory_history() {
    let service = SessionService::from_executor(Arc::new(FakeExecutor::new()));
    assert!(!service.session_status().queue.persisted);
    let task = service.submit_task(request("click 1 2")).unwrap();
    assert_eq!(task.task_id, "task-1");
    assert_eq!(service.task_history().unwrap().count, 1);
}
