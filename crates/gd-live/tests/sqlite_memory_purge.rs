mod sqlite_memory_util;

use gd_live::{BlobDims, CheckpointState, SqliteMemoryStore};
use sqlite_memory_util::now_secs;

#[test]
fn purge_scope_and_purge_all_cover_four_tables_and_checkpoint() {
    let store = SqliteMemoryStore::open_in_memory().unwrap();
    for scope in ["w/a/", "w/b/"] {
        store
            .put_task(&format!("{scope}task"), "t", "active", None)
            .unwrap();
        store
            .put_file(&format!("{scope}note.md"), "content")
            .unwrap();
        let blob = format!("{scope}frame:1");
        store
            .put_blob_with_id(&blob, "frame", "image/jpeg", BlobDims::default(), b"frame")
            .unwrap();
        store
            .append_history("user", "h", None, scope, 1, Some(&blob), None)
            .unwrap();
        store.set_checkpoint(scope, 9).unwrap();
    }
    let purge_a = store.purge_scope("w/a/").unwrap();
    assert_eq!(
        (
            purge_a.tasks,
            purge_a.files,
            purge_a.history_items,
            purge_a.history_blobs
        ),
        (1, 2, 1, 1)
    );
    assert_eq!(purge_a.total(), 5);
    assert!(store.get_task("w/a/task").unwrap().is_none());
    assert!(store.get_file("w/a/note.md").unwrap().is_none());
    assert!(store.get_blob("w/a/frame:1").unwrap().is_none());
    assert!(store.checkpoint("w/a/").unwrap().is_none());
    assert!(store.history(Some("w/a/"), 10).unwrap().is_empty());
    assert!(store.get_task("w/b/task").unwrap().is_some());
    assert!(store.get_file("w/b/note.md").unwrap().is_some());
    assert!(store.get_blob("w/b/frame:1").unwrap().is_some());
    assert_eq!(store.checkpoint_step("w/b/").unwrap(), Some(9));
    assert_eq!(store.history(Some("w/b/"), 10).unwrap().len(), 1);

    let clear_b = store.clear_scope("w/b/").unwrap();
    assert_eq!(
        (
            clear_b.tasks,
            clear_b.files,
            clear_b.history_items,
            clear_b.history_blobs
        ),
        (1, 2, 1, 1)
    );
    assert_eq!(store.stats().unwrap().total_rows(), 0);

    store.put_task("x/task", "t", "active", None).unwrap();
    store.put_file("x/note.md", "content").unwrap();
    store
        .append_history("user", "h", None, "x/", 1, Some("x/frame:1"), None)
        .unwrap();
    store
        .put_blob_with_id(
            "x/frame:1",
            "frame",
            "image/jpeg",
            BlobDims::default(),
            b"f",
        )
        .unwrap();
    let all = store.purge_all().unwrap();
    assert_eq!(
        all.tasks + all.files + all.history_items + all.history_blobs,
        4
    );
    assert_eq!(store.stats().unwrap().total_rows(), 0);
}

#[test]
fn checkpoint_set_get_scope_clear_and_ttl() {
    let store = SqliteMemoryStore::open_in_memory().unwrap();
    assert!(store.checkpoint("w/a/").unwrap().is_none());
    store.set_checkpoint("w/a/", 7).unwrap();
    let state = store.checkpoint("w/a/").unwrap().unwrap();
    assert_eq!((state.step_id, state.scope.as_str()), (7, "w/a/"));
    store.set_checkpoint("w/a", 9).unwrap();
    assert_eq!(store.checkpoint_step("w/a/").unwrap(), Some(9));

    let mut rich = CheckpointState::new("w/c/", 12);
    rich.logical_step = 4;
    rich.primary_goal = Some("use sk-secret1234567890".into());
    store.set_checkpoint_state(&rich).unwrap();
    let loaded = store.checkpoint("w/c/").unwrap().unwrap();
    assert_eq!(loaded.logical_step, 4);
    assert_eq!(loaded.primary_goal.as_deref(), Some("use [REDACTED]"));

    store
        .append_history("user", "in scope", None, "w/a/", 1, None, None)
        .unwrap();
    store.clear_scope("w/a/").unwrap();
    assert!(store.checkpoint("w/a/").unwrap().is_none());
    assert!(store.history(Some("w/a/"), 10).unwrap().is_empty());

    let expired = CheckpointState {
        scope: "w/t/".into(),
        step_id: 1,
        logical_step: 0,
        primary_goal: None,
        updated_at: now_secs() - 8.0 * 86_400.0,
    };
    store.set_checkpoint_state(&expired).unwrap();
    assert!(store.checkpoint("w/t/").unwrap().is_none());
    assert!(store.checkpoint_step("w/t/").unwrap().is_none());
}
