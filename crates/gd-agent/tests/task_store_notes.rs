mod task_store_util;

use gd_agent::TaskStore;
use rusqlite::{params, Connection};
use task_store_util::TempDir;

#[test]
fn notes_filter_limit_order_and_unassigned() {
    let store = TaskStore::open_in_memory().unwrap();
    assert!(store.notes(None, 10).unwrap().is_empty());
    assert!(store.notes(Some(1), 10).unwrap().is_empty());

    let first = store.add("first", false).unwrap();
    let second = store.add("second", false).unwrap();
    store.note_for(Some(first.id), "first").unwrap();
    for i in 0..20 {
        store.note_for(Some(second.id), &i.to_string()).unwrap();
    }
    store.note_for(None, "unassigned").unwrap();

    assert_eq!(store.notes(Some(first.id), 10).unwrap(), vec!["first"]);
    let expected: Vec<String> = (10..20).map(|i| i.to_string()).collect();
    assert_eq!(store.notes(Some(second.id), 10).unwrap(), expected);
    assert_eq!(
        store.notes(Some(second.id), 3).unwrap(),
        vec!["17", "18", "19"]
    );
    assert!(store.notes(Some(second.id + 1), 10).unwrap().is_empty());
    assert_eq!(
        store.notes(None, 3).unwrap(),
        vec!["18", "19", "unassigned"]
    );
    assert!(store.notes(None, 0).unwrap().is_empty());
    assert!(store.notes(Some(first.id), 0).unwrap().is_empty());
    let all = store.notes(None, 1000).unwrap();
    assert_eq!(all.len(), 22);
    assert_eq!(all[0], "first");
    assert_eq!(all[21], "unassigned");

    store.note("active note").unwrap();
    assert_eq!(
        store.notes(Some(first.id), 10).unwrap(),
        vec!["first", "active note"]
    );
    store.done(first.id).unwrap();
    store.note("orphan note").unwrap();
    assert_eq!(
        store.notes(None, 2).unwrap(),
        vec!["active note", "orphan note"]
    );
    store.activate(second.id, None).unwrap();
    store.note("second active").unwrap();
    assert_eq!(
        store.notes(Some(second.id), 1).unwrap(),
        vec!["second active"]
    );
    store.close().unwrap();
}

#[test]
fn note_targets_since_returns_new_ids_and_targets() {
    let store = TaskStore::open_in_memory().unwrap();
    assert!(store.note_targets_since(0).unwrap().is_empty());
    let task = store.add("task", false).unwrap();
    store.note_for(Some(task.id), "one").unwrap();
    store.note_for(None, "two").unwrap();
    assert_eq!(
        store.note_targets_since(0).unwrap(),
        vec![(1, Some(task.id)), (2, None)]
    );
    assert_eq!(store.note_targets_since(1).unwrap(), vec![(2, None)]);
    assert!(store.note_targets_since(2).unwrap().is_empty());
    store.note("three").unwrap();
    assert_eq!(
        store.note_targets_since(2).unwrap(),
        vec![(3, Some(task.id))]
    );
    store.close().unwrap();
}

#[test]
fn log_session_and_history_rows() {
    let tmp = TempDir::new("history");
    let path = tmp.join("tasks.sqlite");
    {
        let store = TaskStore::open_with_session(&path, "session-a").unwrap();
        assert_eq!(store.session(), "session-a");
        let first = store.add("first", true).unwrap();
        let second = store.add("second", false).unwrap();
        store.activate(first.id, None).unwrap();
        store.done(second.id).unwrap();
        store.log("custom", "hello", Some(first.id)).unwrap();
        store.log("orphan", "no task", None).unwrap();
        store.close().unwrap();
    }

    let conn = Connection::open(&path).unwrap();
    let rows: Vec<(Option<i64>, String, String, String, f64)> = conn
        .prepare("SELECT task_id, session, kind, text, created FROM history ORDER BY id")
        .unwrap()
        .query_map(params![], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let expected = [
        (Some(1), "session-a", "task_add", "first"),
        (Some(2), "session-a", "task_add", "second"),
        (Some(1), "session-a", "task_activate", ""),
        (Some(2), "session-a", "task_done", ""),
        (Some(1), "session-a", "custom", "hello"),
        (None, "session-a", "orphan", "no task"),
    ];
    assert_eq!(rows.len(), expected.len());
    for (row, want) in rows.iter().zip(expected.iter()) {
        assert_eq!(row.0, want.0);
        assert_eq!(row.1, want.1);
        assert_eq!(row.2, want.2);
        assert_eq!(row.3, want.3);
        assert!(row.4 > 0.0, "timestamp should be unix seconds: {}", row.4);
    }
    drop(conn);

    let default_session = TaskStore::open(&path).unwrap();
    assert_eq!(default_session.session(), "");
    default_session.log("default", "no session", None).unwrap();
    default_session.close().unwrap();
    let conn = Connection::open(&path).unwrap();
    let session: String = conn
        .query_row(
            "SELECT session FROM history WHERE kind='default'",
            params![],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(session, "");
}

#[test]
fn failed_lookups_do_not_log() {
    let tmp = TempDir::new("nolog");
    let path = tmp.join("tasks.sqlite");
    let store = TaskStore::open(&path).unwrap();
    assert!(store.activate(42, None).unwrap().is_none());
    assert!(store.done(42).unwrap().is_none());
    store.close().unwrap();
    let conn = Connection::open(&path).unwrap();
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM history", params![], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn summary_formats_open_tasks_in_id_order() {
    let store = TaskStore::open_in_memory().unwrap();
    assert_eq!(store.summary().unwrap(), "none");
    let finished = store.add("finished", false).unwrap();
    let waiting = store.add("waiting", false).unwrap();
    let current = store.add("current", true).unwrap();
    store.done(finished.id).unwrap();
    assert_eq!(
        store.summary().unwrap(),
        format!(
            "#{} [queued] waiting\n#{} [active] current",
            waiting.id, current.id
        )
    );
    store.done(waiting.id).unwrap();
    store.done(current.id).unwrap();
    assert_eq!(store.summary().unwrap(), "none");
    store.close().unwrap();
}
