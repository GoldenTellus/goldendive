mod sqlite_memory_util;

use std::collections::HashSet;

use gd_live::{MemoryError, SqliteMemoryStore};
use serde_json::json;
use sqlite_memory_util::TempDir;

#[test]
fn schema_migration_adds_missing_columns_and_indexes() {
    let tmp = TempDir::new("migrate");
    let path = tmp.db_path();
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE tasks (
                task_id TEXT PRIMARY KEY, title TEXT NOT NULL, status TEXT NOT NULL,
                revision INTEGER NOT NULL DEFAULT 1, updated_at REAL NOT NULL
            );
            CREATE TABLE files (path TEXT PRIMARY KEY, content TEXT NOT NULL, updated_at REAL NOT NULL);
            CREATE TABLE history_items (
                step_id INTEGER PRIMARY KEY, ts REAL NOT NULL, role TEXT NOT NULL,
                summary TEXT NOT NULL, frame_blob_id TEXT, audio_blob_id TEXT,
                receipt TEXT NOT NULL DEFAULT ''
            );
            CREATE TABLE history_blobs (
                blob_id TEXT PRIMARY KEY, kind TEXT NOT NULL, mime TEXT NOT NULL,
                width INTEGER DEFAULT 0, height INTEGER DEFAULT 0,
                src_width INTEGER DEFAULT 0, src_height INTEGER DEFAULT 0,
                data BLOB NOT NULL, created_at REAL NOT NULL
            );
            INSERT INTO tasks (task_id, title, status, revision, updated_at)
                VALUES ('old', 'legacy task', 'active', 1, 1.0);
            INSERT INTO files (path, content, updated_at)
                VALUES ('notes/old.txt', 'legacy content', 1.0);
            INSERT INTO history_items (step_id, ts, role, summary, receipt)
                VALUES (1, 1.0, 'user', 'legacy summary', 'ok');",
        )
        .unwrap();
    }
    let store = SqliteMemoryStore::open(&path).unwrap();
    let task = store.get_task("old").unwrap().unwrap();
    assert_eq!((task.title.as_str(), task.revision), ("legacy task", 1));
    let file = store.get_file("notes/old.txt").unwrap().unwrap();
    assert_eq!(
        (file.content.as_str(), file.revision),
        ("legacy content", 1)
    );
    let item = store.history_item(1).unwrap().unwrap();
    assert_eq!(item.summary, "legacy summary");
    assert_eq!(item.scope_key, "");
    assert_eq!(item.logical_step, 0);
    assert_eq!(item.archived_at, 0.0);
    store
        .put_task("new", "new task", "queued", Some(&json!({"k": 1})))
        .unwrap();
    store.put_file("notes/new.txt", "new content").unwrap();
    store.close().unwrap();

    let conn = rusqlite::Connection::open(&path).unwrap();
    let columns = |table: &str| -> Vec<String> {
        let mut stmt = conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .unwrap();
        stmt.query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    assert!(columns("tasks").contains(&"meta_json".to_string()));
    assert!(columns("files").contains(&"revision".to_string()));
    let history_cols = columns("history_items");
    for needed in ["scope_key", "logical_step", "archived_at"] {
        assert!(
            history_cols.contains(&needed.to_string()),
            "missing {needed}"
        );
    }
    let mut stmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'index'")
        .unwrap();
    let indexes: HashSet<String> = stmt
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    for needed in [
        "idx_history_scope_step",
        "idx_history_expiry",
        "idx_history_frame_ref",
        "idx_history_audio_ref",
    ] {
        assert!(indexes.contains(needed), "missing index {needed}");
    }
}

#[test]
fn task_crud_revision_prefix_and_delete() {
    let store = SqliteMemoryStore::open_in_memory().unwrap();
    assert!(store.get_task("missing").unwrap().is_none());
    assert!(matches!(
        store.put_task("", "title", "active", None),
        Err(MemoryError::EmptyField(_))
    ));
    store
        .put_task(
            "w/a/task-1",
            "first from sk-secret1234567890",
            "active",
            Some(&json!({"step": 1})),
        )
        .unwrap();
    store
        .put_task("w/a/task-2", "second", "queued", None)
        .unwrap();
    store
        .put_task("w/b/task-3", "third", "active", None)
        .unwrap();
    let first = store.get_task("w/a/task-1").unwrap().unwrap();
    assert_eq!(first.revision, 1);
    assert_eq!(first.status, "active");
    assert_eq!(first.meta, json!({"step": 1}));
    assert!(first.title.starts_with("first from [REDACTED]"));

    store
        .put_task("w/a/task-1", "updated", "done", Some(&json!({"step": 2})))
        .unwrap();
    let updated = store.get_task("w/a/task-1").unwrap().unwrap();
    assert_eq!((updated.title.as_str(), updated.revision), ("updated", 2));
    assert_eq!(updated.status, "done");
    assert_eq!(updated.meta, json!({"step": 2}));

    assert_eq!(store.list_tasks("").unwrap().len(), 3);
    let scope_a = store.list_tasks("w/a/").unwrap();
    assert_eq!(scope_a.len(), 2);
    assert!(scope_a.iter().all(|t| t.task_id.starts_with("w/a/")));
    assert!(store.delete_task("w/a/task-2").unwrap());
    assert!(!store.delete_task("w/a/task-2").unwrap());
    assert!(store.get_task("w/a/task-2").unwrap().is_none());
}

#[test]
fn file_crud_revision_prefix_and_checkpoint_hidden() {
    let store = SqliteMemoryStore::open_in_memory().unwrap();
    let first = store
        .put_file("notes/a.md", "hello sk-abc1234567890")
        .unwrap();
    assert_eq!(first.revision, 1);
    assert_eq!(first.content, "hello [REDACTED]");
    let second = store.put_file("notes/a.md", "updated").unwrap();
    assert_eq!((second.revision, second.content.as_str()), (2, "updated"));
    store.put_file("w/b/notes/b.md", "b").unwrap();
    assert_eq!(
        store.get_file("notes/a.md").unwrap().unwrap().content,
        "updated"
    );
    assert!(store.get_file("missing").unwrap().is_none());
    assert_eq!(store.list_files("").unwrap().len(), 2);
    assert_eq!(store.list_files("w/b/").unwrap().len(), 1);
    store.set_checkpoint("notes/", 5).unwrap();
    assert!(store
        .list_files("")
        .unwrap()
        .iter()
        .all(|f| !f.path.ends_with(".checkpoint.json")));
    assert!(store.delete_file("notes/a.md").unwrap());
    assert!(!store.delete_file("notes/a.md").unwrap());
}
