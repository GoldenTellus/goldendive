mod task_store_util;

use gd_agent::{Task, TaskStatus, TaskStore};

fn ids(tasks: &[Task]) -> Vec<i64> {
    tasks.iter().map(|task| task.id).collect()
}

#[test]
fn status_strings_and_parse() {
    for status in [TaskStatus::Active, TaskStatus::Queued, TaskStatus::Done] {
        assert_eq!(TaskStatus::parse(status.as_str()), Some(status));
    }
    assert_eq!(TaskStatus::parse("unknown"), None);
    assert_eq!(TaskStatus::parse(""), None);
}

#[test]
fn add_requeue_activate_and_done_transitions() {
    let store = TaskStore::open_in_memory().unwrap();
    let first = store.add("first", false).unwrap();
    assert_eq!((first.id, first.status), (1, TaskStatus::Active));
    let second = store.add("second", false).unwrap();
    assert_eq!((second.id, second.status), (2, TaskStatus::Queued));
    let third = store.add("third", true).unwrap();
    assert_eq!((third.id, third.status), (3, TaskStatus::Active));
    assert_eq!(store.get(1).unwrap().unwrap().status, TaskStatus::Queued);
    assert_eq!(store.active().unwrap().unwrap().id, 3);

    store.requeue_active().unwrap();
    assert!(store.active().unwrap().is_none());
    assert_eq!(
        ids(&store.list(Some(TaskStatus::Queued)).unwrap()),
        vec![1, 2, 3]
    );

    let fourth = store.add("fourth", false).unwrap();
    assert_eq!((fourth.id, fourth.status), (4, TaskStatus::Active));
    assert_eq!(store.active().unwrap().unwrap().id, 4);

    assert_eq!(store.activate(999, None).unwrap(), None);
    assert_eq!(store.done(999).unwrap(), None);
    let activated = store.activate(2, None).unwrap().unwrap();
    assert_eq!(
        (activated.id, activated.status, activated.title.as_str()),
        (2, TaskStatus::Active, "second")
    );
    assert_eq!(
        store.get(fourth.id).unwrap().unwrap().status,
        TaskStatus::Queued
    );
    let renamed = store.activate(2, Some("renamed")).unwrap().unwrap();
    assert_eq!(renamed.title, "renamed");
    assert_eq!(store.get(2).unwrap().unwrap().title, "renamed");
    assert_eq!(store.active().unwrap().unwrap().id, 2);

    let finished = store.done(2).unwrap().unwrap();
    assert_eq!(finished.status, TaskStatus::Done);
    // A finished task can be explicitly reactivated, like upstream.
    let again = store.activate(2, None).unwrap().unwrap();
    assert_eq!(again.status, TaskStatus::Active);
    store.close().unwrap();
}

#[test]
fn list_and_recent_ordering_and_filters() {
    let store = TaskStore::open_in_memory().unwrap();
    let a = store.add("a", true).unwrap();
    let b = store.add("b", false).unwrap();
    let c = store.add("c", false).unwrap();
    store.done(b.id).unwrap();
    let d = store.add("d", false).unwrap();

    assert_eq!(ids(&store.list(None).unwrap()), vec![1, 2, 3, 4]);
    assert_eq!(
        ids(&store.list(Some(TaskStatus::Active)).unwrap()),
        vec![a.id]
    );
    assert_eq!(
        ids(&store.list(Some(TaskStatus::Queued)).unwrap()),
        vec![c.id, d.id]
    );
    assert_eq!(
        ids(&store.list(Some(TaskStatus::Done)).unwrap()),
        vec![b.id]
    );
    assert_eq!(ids(&store.recent(2).unwrap()), vec![3, 4]);
    assert_eq!(ids(&store.recent(1).unwrap()), vec![4]);
    assert_eq!(ids(&store.recent(10).unwrap()), vec![1, 2, 3, 4]);
    assert!(store.recent(0).unwrap().is_empty());
    assert_eq!(store.active().unwrap().unwrap().id, a.id);
    assert_eq!(store.get(c.id).unwrap().unwrap().status, TaskStatus::Queued);
    store.close().unwrap();
}

#[test]
fn for_observe_cutoff_semantics() {
    let store = TaskStore::open_in_memory().unwrap();
    let t1 = store.add("1", true).unwrap();
    store.done(t1.id).unwrap();
    let t2 = store.add("2", true).unwrap();
    let t3 = store.add("3", false).unwrap();
    let t4 = store.add("4", false).unwrap();
    store.activate(t3.id, None).unwrap();
    store.done(t3.id).unwrap();
    store.activate(t2.id, None).unwrap();
    let t5 = store.add("5", false).unwrap();
    store.done(t5.id).unwrap();
    let t6 = store.add("6", false).unwrap();
    assert_eq!(ids(&store.list(None).unwrap()), vec![1, 2, 3, 4, 5, 6]);

    let (visible, omitted) = store.for_observe(0).unwrap();
    assert_eq!(ids(&visible), vec![2, 4, 6]);
    assert_eq!(omitted, 3);

    let (visible, omitted) = store.for_observe(1).unwrap();
    assert_eq!(ids(&visible), vec![2, 4, 5, 6]);
    assert_eq!(omitted, 2);

    let (visible, omitted) = store.for_observe(2).unwrap();
    assert_eq!(ids(&visible), vec![2, 3, 4, 5, 6]);
    assert_eq!(omitted, 1);

    for kept in [3, 100, i64::MAX] {
        let (visible, omitted) = store.for_observe(kept).unwrap();
        assert_eq!(ids(&visible), vec![1, 2, 3, 4, 5, 6]);
        assert_eq!(omitted, 0);
    }
    let (visible, omitted) = store.for_observe(-5).unwrap();
    assert_eq!(ids(&visible), vec![2, 4, 6]);
    assert_eq!(omitted, 3);
    assert_eq!(t4.id, 4);
    assert_eq!(t6.id, 6);

    let plain = TaskStore::open_in_memory().unwrap();
    let p1 = plain.add("a", false).unwrap();
    let p2 = plain.add("b", false).unwrap();
    assert_eq!(plain.for_observe(0).unwrap(), (vec![p1, p2], 0));
    assert_eq!(plain.for_observe(10).unwrap().1, 0);
    store.close().unwrap();
    plain.close().unwrap();
}
