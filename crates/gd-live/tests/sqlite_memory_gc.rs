mod sqlite_memory_util;

use gd_live::{BlobDims, MemoryBudget, SqliteMemoryStore};
use rusqlite::params;
use sqlite_memory_util::{now_secs, TempDir};

#[test]
fn ttl_gc_removes_expired_rows_and_keeps_fresh_rows() {
    let tmp = TempDir::new("ttl");
    let path = tmp.db_path();
    let store = SqliteMemoryStore::open(&path).unwrap();
    store.put_task("old/task", "old", "active", None).unwrap();
    store.put_file("old/note.md", "old").unwrap();
    store
        .put_blob_with_id(
            "old/frame:1",
            "frame",
            "image/jpeg",
            BlobDims::default(),
            b"old-frame",
        )
        .unwrap();
    store
        .append_history(
            "user",
            "old item",
            None,
            "old/",
            1,
            Some("old/frame:1"),
            None,
        )
        .unwrap();
    store.set_checkpoint("old/", 3).unwrap();

    store
        .put_task("fresh/task", "fresh", "active", None)
        .unwrap();
    store.put_file("fresh/note.md", "fresh").unwrap();
    store
        .put_blob_with_id(
            "fresh/frame:1",
            "frame",
            "image/jpeg",
            BlobDims::default(),
            b"fresh-frame",
        )
        .unwrap();
    store
        .append_history(
            "user",
            "fresh item",
            None,
            "fresh/",
            1,
            Some("fresh/frame:1"),
            None,
        )
        .unwrap();
    store.set_checkpoint("fresh/", 5).unwrap();

    let old_ts = now_secs() - 8.0 * 86_400.0;
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute(
            "UPDATE tasks SET updated_at = ?1 WHERE task_id LIKE 'old/%'",
            params![old_ts],
        )
        .unwrap();
        conn.execute(
            "UPDATE files SET updated_at = ?1 WHERE path LIKE 'old/%'",
            params![old_ts],
        )
        .unwrap();
        conn.execute(
            "UPDATE history_items SET archived_at = ?1 WHERE scope_key = 'old/'",
            params![old_ts],
        )
        .unwrap();
        conn.execute(
            "UPDATE history_blobs SET created_at = ?1 WHERE blob_id LIKE 'old/%'",
            params![old_ts],
        )
        .unwrap();
    }
    let report = store.gc(now_secs()).unwrap();
    assert_eq!(report.expired_tasks, 1);
    assert_eq!(report.expired_files, 2, "old note + old checkpoint");
    assert_eq!(report.expired_items, 1);
    assert_eq!(report.expired_blobs, 1);
    assert!(report.bytes_freed > 0);

    assert!(store.get_task("old/task").unwrap().is_none());
    assert!(store.get_file("old/note.md").unwrap().is_none());
    assert!(store.get_blob("old/frame:1").unwrap().is_none());
    assert!(store.history(Some("old/"), 10).unwrap().is_empty());
    assert!(store.checkpoint("old/").unwrap().is_none());

    assert!(store.get_task("fresh/task").unwrap().is_some());
    assert!(store.get_file("fresh/note.md").unwrap().is_some());
    assert!(store.get_blob("fresh/frame:1").unwrap().is_some());
    assert_eq!(store.history(Some("fresh/"), 10).unwrap().len(), 1);
    assert_eq!(store.checkpoint_step("fresh/").unwrap(), Some(5));
    store.close().unwrap();
}

#[test]
fn quota_gc_evicts_oldest_items_and_blobs_to_fit_budget() {
    let store = SqliteMemoryStore::open_in_memory()
        .unwrap()
        .with_limits(MemoryBudget {
            ttl_days: 7,
            max_bytes: 1200,
        });
    let data = vec![b'x'; 300];
    let mut ids = Vec::new();
    for i in 0..3 {
        let blob_id = format!("frame:{i}");
        store
            .put_blob_with_id(&blob_id, "frame", "image/jpeg", BlobDims::default(), &data)
            .unwrap();
        let summary = format!("summary {i} {}", "y".repeat(90));
        let step = store
            .append_history("user", &summary, None, "w/q/", i, Some(&blob_id), None)
            .unwrap();
        ids.push(step);
    }
    let before = store.stats().unwrap().total_bytes();
    assert!(before > 1200, "expected over-quota payload, got {before}");
    let report = store.gc(now_secs()).unwrap();
    let after = store.stats().unwrap().total_bytes();
    assert!(after <= 1200, "after={after}");
    assert!(report.quota_evicted_items >= 1);
    assert!(report.quota_evicted_blobs >= 1);
    assert!(report.bytes_freed >= before - 1200);
    assert!(
        store.history_item(ids[0]).unwrap().is_none(),
        "oldest item evicted"
    );
    assert!(store.history_item(ids[1]).unwrap().is_some());
    assert!(store.history_item(ids[2]).unwrap().is_some(), "newest kept");
    assert!(store.get_blob("frame:0").unwrap().is_none());
    assert!(store.get_blob("frame:2").unwrap().is_some());
}

#[test]
fn quota_gc_falls_back_to_blobs_files_and_tasks() {
    let store = SqliteMemoryStore::open_in_memory()
        .unwrap()
        .with_limits(MemoryBudget {
            ttl_days: 7,
            max_bytes: 100,
        });
    store
        .put_blob_with_id(
            "doc:big",
            "doc",
            "application/octet-stream",
            BlobDims::default(),
            &[0u8; 200],
        )
        .unwrap();
    store.put_file("notes/a.md", &"a".repeat(50)).unwrap();
    store.put_task("t", "title", "active", None).unwrap();
    let report = store.gc(now_secs()).unwrap();
    assert!(store.stats().unwrap().total_bytes() <= 100);
    assert_eq!(report.quota_evicted_items, 0);
    assert_eq!(report.quota_evicted_blobs, 1);
    assert!(report.bytes_freed > 0);
    assert!(store.get_blob("doc:big").unwrap().is_none());
    assert!(store.get_file("notes/a.md").unwrap().is_some());
    assert!(store.get_task("t").unwrap().is_some());

    let tiny = SqliteMemoryStore::open_in_memory()
        .unwrap()
        .with_limits(MemoryBudget {
            ttl_days: 7,
            max_bytes: 5,
        });
    tiny.put_file("notes/a.md", "content").unwrap();
    tiny.put_task("t", "title", "active", None).unwrap();
    let report = tiny.gc(now_secs()).unwrap();
    assert_eq!(report.quota_evicted_files, 1);
    assert_eq!(report.quota_evicted_tasks, 1);
    assert_eq!(tiny.stats().unwrap().total_rows(), 0);
}
