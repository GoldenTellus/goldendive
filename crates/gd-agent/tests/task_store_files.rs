mod task_store_util;

use std::sync::Arc;
use std::thread;

use gd_agent::{TaskStatus, TaskStore, TaskStoreError};
use rusqlite::{params, Connection};
use task_store_util::TempDir;

#[test]
fn ids_are_monotonic_across_reopen_and_sessions() {
    let tmp = TempDir::new("reopen");
    let path = tmp.join("nested/tasks.sqlite");
    {
        let store = TaskStore::open_with_session(&path, "s1").unwrap();
        assert_eq!(store.add("a", false).unwrap().id, 1);
        store.add("b", false).unwrap();
        store.close().unwrap();
    }
    {
        let store = TaskStore::open_with_session(&path, "s2").unwrap();
        assert_eq!(store.add("c", false).unwrap().id, 3);
        assert_eq!(
            store
                .list(None)
                .unwrap()
                .iter()
                .map(|t| t.id)
                .collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        assert_eq!(store.list(None).unwrap()[0].title, "a");
        store.close().unwrap();
    }
    let conn = Connection::open(&path).unwrap();
    let sessions: Vec<String> = conn
        .prepare("SELECT session FROM history WHERE kind='task_add' ORDER BY id")
        .unwrap()
        .query_map(params![], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(sessions, vec!["s1", "s1", "s2"]);
}

#[test]
fn memory_stores_are_independent() {
    let first = TaskStore::open_in_memory().unwrap();
    let second = TaskStore::open(":memory:").unwrap();
    assert_eq!(first.add("first", false).unwrap().id, 1);
    assert_eq!(second.add("second", false).unwrap().id, 1);
    assert_eq!(first.list(None).unwrap().len(), 1);
    assert_eq!(second.list(None).unwrap().len(), 1);
    assert_eq!(second.list(None).unwrap()[0].title, "second");
    first.close().unwrap();
    second.close().unwrap();
}

#[cfg(unix)]
#[test]
fn file_and_directory_permissions_are_private() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let tmp = TempDir::new("perm");
    let db_path = tmp.join("private/nested/tasks.sqlite");
    let store = TaskStore::open(&db_path).unwrap();
    store.add("task", false).unwrap();
    store.close().unwrap();

    let mode = |path: &std::path::Path| -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    };
    assert_eq!(mode(&db_path), 0o600);
    assert_eq!(mode(&tmp.join("private")), 0o700);
    assert_eq!(mode(&tmp.join("private/nested")), 0o700);

    // An existing database file is tightened to 0600 on reopen.
    fs::set_permissions(&db_path, fs::Permissions::from_mode(0o644)).unwrap();
    let reopened = TaskStore::open(&db_path).unwrap();
    reopened.close().unwrap();
    assert_eq!(mode(&db_path), 0o600);
    let reopened = TaskStore::open(&db_path).unwrap();
    assert_eq!(reopened.get(1).unwrap().unwrap().title, "task");
    reopened.close().unwrap();
}

#[cfg(unix)]
#[test]
fn symlink_paths_and_parents_are_refused() {
    use std::fs;
    use std::os::unix::fs::symlink;

    let tmp = TempDir::new("symlink");
    let real_db = tmp.join("real.sqlite");
    let store = TaskStore::open(&real_db).unwrap();
    store.add("kept", false).unwrap();
    store.close().unwrap();

    let link_db = tmp.join("link.sqlite");
    symlink(&real_db, &link_db).unwrap();
    let err = TaskStore::open(&link_db).unwrap_err();
    assert!(
        matches!(&err, TaskStoreError::Symlink(path) if path == &link_db),
        "unexpected error: {err:?}"
    );

    let real_dir = tmp.join("real-dir");
    fs::create_dir_all(&real_dir).unwrap();
    let link_dir = tmp.join("link-dir");
    symlink(&real_dir, &link_dir).unwrap();
    let err = TaskStore::open(link_dir.join("tasks.sqlite")).unwrap_err();
    assert!(
        matches!(&err, TaskStoreError::Symlink(path) if path == &link_dir),
        "unexpected error: {err:?}"
    );

    let dangling = tmp.join("dangling.sqlite");
    symlink(tmp.join("missing.sqlite"), &dangling).unwrap();
    assert!(matches!(
        TaskStore::open(&dangling).unwrap_err(),
        TaskStoreError::Symlink(_)
    ));

    let store = TaskStore::open(&real_db).unwrap();
    assert_eq!(store.list(None).unwrap().len(), 1);
    store.close().unwrap();
}

#[test]
fn special_characters_in_parent_paths_still_work() {
    let tmp = TempDir::new("chars");
    let path = tmp
        .join("C# projects")
        .join("ticket #42")
        .join("100% done")
        .join("tasks.sqlite");
    let store = TaskStore::open(&path).unwrap();
    store.add("first", false).unwrap();
    store.close().unwrap();
    let store = TaskStore::open(&path).unwrap();
    assert_eq!(store.add("second", false).unwrap().id, 2);
    store.close().unwrap();
}

#[test]
fn concurrent_usage_keeps_ids_unique_and_one_active() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<TaskStore>();

    let store = Arc::new(TaskStore::open_in_memory().unwrap());
    let mut handles = Vec::new();
    for worker in 0..4 {
        let store = Arc::clone(&store);
        handles.push(thread::spawn(move || {
            for item in 0..10 {
                let title = format!("w{worker}-{item}");
                let task = store.add(&title, false).unwrap();
                store.note_for(Some(task.id), &title).unwrap();
                store.log("worker", &title, Some(task.id)).unwrap();
            }
        }));
    }
    for handle in handles {
        handle.join().unwrap();
    }

    let tasks = store.list(None).unwrap();
    assert_eq!(tasks.len(), 40);
    let mut ids: Vec<i64> = tasks.iter().map(|task| task.id).collect();
    ids.sort_unstable();
    assert_eq!(ids, (1..=40).collect::<Vec<_>>());
    assert_eq!(
        tasks
            .iter()
            .filter(|task| task.status == TaskStatus::Active)
            .count(),
        1
    );
    for task in &tasks {
        assert_eq!(
            store.notes(Some(task.id), 10).unwrap(),
            vec![task.title.clone()]
        );
    }
    drop(store);
}
