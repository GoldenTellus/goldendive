use gd_agent::TaskStore;

#[test]
fn history_filters_by_kind_and_returns_last_rows_in_ascending_order() {
    let store = TaskStore::open_with_session(":memory:", "desk-1").unwrap();
    let first = store.add("first", false).unwrap();
    store
        .log("session_task", "{\"n\":1}", Some(first.id))
        .unwrap();
    store.log("other", "ignored", None).unwrap();
    store
        .log("session_task", "{\"n\":2}", Some(first.id))
        .unwrap();
    store
        .log("session_task", "{\"n\":3}", Some(first.id))
        .unwrap();

    let all = store.history(None, 10).unwrap();
    assert_eq!(all.len(), 5);
    assert_eq!(all[0].kind, "task_add");
    assert_eq!(all[0].session.as_deref(), Some("desk-1"));
    assert_eq!(all[0].task_id, Some(first.id));

    let filtered = store.history(Some("session_task"), 2).unwrap();
    assert_eq!(filtered.len(), 2);
    assert_eq!(filtered[0].text, "{\"n\":2}");
    assert_eq!(filtered[1].text, "{\"n\":3}");
    assert!(filtered[0].id < filtered[1].id);
    assert!(filtered[0].created > 0.0);

    let none = store.history(Some("missing"), 10).unwrap();
    assert!(none.is_empty());
}

#[test]
fn max_task_id_tracks_rows_and_ignores_notes_history() {
    let store = TaskStore::open_in_memory().unwrap();
    assert_eq!(store.max_task_id().unwrap(), 0);
    let first = store.add("first", false).unwrap();
    store.note("a note").unwrap();
    store.log("kind", "text", None).unwrap();
    assert_eq!(store.max_task_id().unwrap(), first.id);
    let second = store.add("second", false).unwrap();
    assert_eq!(store.max_task_id().unwrap(), second.id);
    assert!(second.id > first.id);
}
