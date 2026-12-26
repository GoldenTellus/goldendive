use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use gd_live::memory::SqliteMemoryStore;

use super::MemorySettingsService;

static NEXT_TEMP: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_TEMP.fetch_add(1, Ordering::SeqCst);
        let path = PathBuf::from(format!(
            "/tmp/gd-memory-settings-{}-{label}-{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        Self(path)
    }

    fn db(&self) -> PathBuf {
        self.0.join("fastbrain-memory.sqlite")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn missing_db_reports_missing_without_creating_a_file() {
    let temp = TempDir::new("missing");
    let service = MemorySettingsService::with_path(temp.db());
    let view = service.view();
    assert_eq!(view.state, "missing");
    assert!(!view.exists);
    assert_eq!(view.total_rows, 0);
    assert!(view.tables.is_empty());
    assert!(!temp.db().exists());
}

#[test]
fn stats_reflect_seeded_rows_and_clear_requires_confirmation() {
    let temp = TempDir::new("stats");
    let service = MemorySettingsService::with_path(temp.db());
    {
        let store = SqliteMemoryStore::open(temp.db()).unwrap();
        store.put_task("task-1", "one", "done", None).unwrap();
        store.put_task("task-2", "two", "running", None).unwrap();
    }
    let view = service.view();
    assert_eq!(view.state, "ok");
    assert!(view.exists);
    assert_eq!(view.total_rows, 2);
    let tasks = view.tables.iter().find(|t| t.name == "tasks").unwrap();
    assert_eq!(tasks.rows, 2);
    assert!(tasks.bytes > 0);
    assert_eq!(view.ttl_days, 7);
    assert_eq!(view.max_bytes, 256 * 1024 * 1024);

    let error = service.clear(false).unwrap_err();
    assert_eq!(error.status, 400);
    assert_eq!(error.code, "confirmation_required");
    assert_eq!(service.view().total_rows, 2);

    let cleared = service.clear(true).unwrap();
    assert_eq!(cleared.tasks, 2);
    assert_eq!(cleared.total, 2);
    assert_eq!(cleared.view.total_rows, 0);
}

#[test]
fn gc_runs_and_reports_without_error() {
    let temp = TempDir::new("gc");
    let service = MemorySettingsService::with_path(temp.db());
    {
        let store = SqliteMemoryStore::open(temp.db()).unwrap();
        store.put_task("task-1", "one", "done", None).unwrap();
    }
    let outcome = service.gc_at(0.0).unwrap();
    assert_eq!(outcome.view.state, "ok");
    assert!(outcome.total <= 1);
    assert_eq!(outcome.view.total_rows, service.view().total_rows);
}

#[test]
fn insecure_symlink_db_is_reported_invalid_and_writes_fail() {
    let temp = TempDir::new("symlink");
    let real = temp.0.join("real.sqlite");
    let _ = std::fs::write(&real, b"");
    std::os::unix::fs::symlink(&real, temp.db()).unwrap();
    let service = MemorySettingsService::with_path(temp.db());
    let view = service.view();
    assert_eq!(view.state, "invalid");
    assert!(view.error.unwrap_or_default().contains("symlink"));
    let error = service.clear(true).unwrap_err();
    assert_eq!(error.code, "insecure_memory_db");
    assert_eq!(error.status, 400);
}
