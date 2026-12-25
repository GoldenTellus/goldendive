mod sqlite_memory_util;

use std::collections::HashSet;
use std::sync::Arc;

use gd_live::{
    BlobDims, MemoryBudget, MemoryError, MemoryStore, SqliteMemoryStore, MAX_BLOB_BYTES, TABLES,
};
use serde_json::json;
use sqlite_memory_util::TempDir;

#[test]
fn history_append_read_scope_and_fallback() {
    let store = SqliteMemoryStore::open_in_memory().unwrap();
    let s1 = store
        .append_history("user", "first", None, "w/a/", 1, None, None)
        .unwrap();
    let s2 = store
        .append_history(
            "assistant",
            "second",
            Some("receipt-2"),
            "w/a/",
            2,
            None,
            None,
        )
        .unwrap();
    let s3 = store
        .append_history("user", "third", Some("receipt-3"), "w/a/", 3, None, None)
        .unwrap();
    let b1 = store
        .append_history("user", "other scope", None, "w/b/", 1, None, None)
        .unwrap();
    assert!(s1 < s2 && s2 < s3 && b1 > s3);
    let item = store.history_item(s2).unwrap().unwrap();
    assert_eq!(
        (
            item.role.as_str(),
            item.summary.as_str(),
            item.receipt.as_str()
        ),
        ("assistant", "second", "receipt-2")
    );
    assert_eq!((item.scope_key.as_str(), item.logical_step), ("w/a/", 2));
    assert!(!item.has_frame());
    assert!(store.history_item(9999).unwrap().is_none());
    assert_eq!(store.history(Some("w/a/"), 10).unwrap().len(), 3);
    assert_eq!(store.history(Some("w/b/"), 10).unwrap().len(), 1);
    assert!(store.history(Some("w/a/"), 0).unwrap().is_empty());
    let last_two = store.history(None, 2).unwrap();
    assert_eq!(
        last_two.iter().map(|h| h.step_id).collect::<Vec<_>>(),
        vec![s3, b1]
    );
    let legacy = store
        .append_history("user", "legacy", None, "", 0, Some("w/a/frame:7"), None)
        .unwrap();
    let scoped = store.history(Some("w/a/"), 10).unwrap();
    assert!(scoped.iter().any(|h| h.step_id == legacy));
    assert_eq!(scoped.len(), 4);
}

#[test]
fn blob_roundtrip_with_dims_and_size_cap() {
    let store = SqliteMemoryStore::open_in_memory().unwrap();
    let dims = BlobDims::new(64, 48, 128, 96);
    let id = store
        .put_blob("frame", "image/jpeg", dims, b"jpeg-bytes")
        .unwrap();
    let blob = store.get_blob(&id).unwrap().unwrap();
    assert_eq!(
        (blob.kind.as_str(), blob.mime.as_str(), blob.dims),
        ("frame", "image/jpeg", dims)
    );
    assert_eq!(blob.data, b"jpeg-bytes");
    assert!(store.get_blob("missing").unwrap().is_none());
    store
        .put_blob_with_id(
            "w/a/frame:1",
            "frame",
            "image/jpeg",
            BlobDims::default(),
            b"x",
        )
        .unwrap();
    assert_eq!(store.get_blob("w/a/frame:1").unwrap().unwrap().data, b"x");
    let too_big = vec![0u8; MAX_BLOB_BYTES + 1];
    assert!(matches!(
        store.put_blob("frame", "image/jpeg", BlobDims::default(), &too_big),
        Err(MemoryError::BlobTooLarge(_))
    ));
    assert!(store.get_blob("frame:too-big").unwrap().is_none());
}

#[test]
fn file_reopen_persistence_and_in_memory_api() {
    let tmp = TempDir::new("reopen");
    let path = tmp.join("nested/memory.sqlite");
    let blob_id = {
        let store = SqliteMemoryStore::open(&path)
            .unwrap()
            .with_limits(MemoryBudget {
                ttl_days: 7,
                max_bytes: 100_000,
            });
        assert_eq!(store.budget().ttl_days, 7);
        store
            .put_task("t1", "persist me", "active", Some(&json!({"n": 1})))
            .unwrap();
        store.put_file("vfs/notes.md", "persisted file").unwrap();
        let blob_id = store
            .put_blob(
                "audio",
                "audio/wav",
                BlobDims::new(16, 0, 0, 0),
                b"wav-data",
            )
            .unwrap();
        store
            .append_history(
                "user",
                "persisted history",
                Some("ok"),
                "w/a/",
                1,
                Some(&blob_id),
                None,
            )
            .unwrap();
        store.set_checkpoint("w/a/", 42).unwrap();
        store.close().unwrap();
        blob_id
    };
    let reopened = SqliteMemoryStore::open(&path).unwrap();
    assert_eq!(
        reopened.get_task("t1").unwrap().unwrap().title,
        "persist me"
    );
    assert_eq!(
        reopened.get_file("vfs/notes.md").unwrap().unwrap().content,
        "persisted file"
    );
    assert_eq!(
        reopened.get_blob(&blob_id).unwrap().unwrap().data,
        b"wav-data"
    );
    let history = reopened.history(Some("w/a/"), 10).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].summary, "persisted history");
    assert_eq!(reopened.checkpoint_step("w/a/").unwrap(), Some(42));
    let stats = reopened.stats().unwrap();
    assert_eq!((stats.tasks.rows, stats.files.rows), (1, 2));
    assert_eq!((stats.history_items.rows, stats.history_blobs.rows), (1, 1));
    assert_eq!(stats.total_rows(), 5);
    reopened.close().unwrap();

    let memory = SqliteMemoryStore::open(":memory:").unwrap();
    assert!(memory.put_task("mem", "in memory", "active", None).is_ok());
    assert!(memory.get_task("mem").unwrap().is_some());
    let legacy = MemoryStore::new(MemoryBudget::default());
    assert!(legacy.is_empty());
    assert_eq!(TABLES.len(), 4);
}

#[test]
fn send_sync_and_basic_concurrency() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<SqliteMemoryStore>();
    let store = Arc::new(SqliteMemoryStore::open_in_memory().unwrap());
    let mut handles = Vec::new();
    for thread in 0..4 {
        let store = Arc::clone(&store);
        handles.push(std::thread::spawn(move || {
            let mut ids = Vec::new();
            for i in 0..25 {
                let summary = format!("t{thread}-{i}");
                let id = store
                    .append_history("user", &summary, None, "w/c/", i, None, None)
                    .unwrap();
                ids.push(id);
                store
                    .put_task(&format!("w/c/t{thread}-{i}"), "concurrent", "active", None)
                    .unwrap();
            }
            ids
        }));
    }
    let mut all_ids = Vec::new();
    for handle in handles {
        all_ids.extend(handle.join().unwrap());
    }
    let unique: HashSet<i64> = all_ids.iter().copied().collect();
    assert_eq!(unique.len(), 100);
    assert_eq!(store.history(Some("w/c/"), 500).unwrap().len(), 100);
    assert_eq!(store.list_tasks("w/c/").unwrap().len(), 100);
}
