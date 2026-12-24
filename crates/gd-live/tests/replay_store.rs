use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use gd_live::{ReplayConfig, ReplayStore};
use serde_json::json;

static NEXT: AtomicU64 = AtomicU64::new(0);

fn temp_root() -> PathBuf {
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    let p = std::env::temp_dir().join(format!("gd-replay-{}-{id}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn disabled_replay_creates_nothing_and_enabled_writes_warning_index() {
    let root = temp_root();
    assert!(ReplayStore::start(&root, "run-1", ReplayConfig::default())
        .unwrap()
        .is_none());
    assert!(!root.join("run-1").exists());

    let cfg = ReplayConfig {
        enabled: true,
        max_events: 2,
        max_bytes: 1024,
    };
    let mut store = ReplayStore::start(&root, "run-1", cfg).unwrap().unwrap();
    assert!(store.record("transcript", json!({"text": "hi"})).unwrap());
    assert!(store
        .record("action", json!({"line": "click 1 2"}))
        .unwrap());
    assert!(!store.record("transcript", json!({"text": "late"})).unwrap());
    assert!(store.is_stopped());
    assert_eq!(store.events(), 2);
    let events = fs::read_to_string(store.dir().join("events.jsonl")).unwrap();
    assert!(events.contains("click 1 2"));
    assert!(!events.contains("late"));
    let index = fs::read_to_string(store.dir().join("index.html")).unwrap();
    assert!(index.to_lowercase().contains("not encrypted"));
    assert!(index.contains("run-1"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rejects_unsafe_ids_existing_episodes_and_symlink_roots() {
    let root = temp_root();
    let cfg = ReplayConfig {
        enabled: true,
        max_events: 10,
        max_bytes: 1024,
    };
    assert!(ReplayStore::start(&root, "../escape", cfg).is_err());
    assert!(ReplayStore::start(&root, ".hidden", cfg).is_err());
    assert!(ReplayStore::start(&root, "", cfg).is_err());
    assert!(ReplayStore::start(&root, "run-2", cfg).unwrap().is_some());
    assert!(ReplayStore::start(&root, "run-2", cfg).is_err());

    #[cfg(unix)]
    {
        let real = temp_root();
        let link = root.join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(ReplayStore::start(&link, "run-3", cfg).is_err());
        let _ = fs::remove_dir_all(&real);
    }
    let _ = fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn replay_files_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let root = temp_root();
    let cfg = ReplayConfig {
        enabled: true,
        max_events: 10,
        max_bytes: 1024,
    };
    let store = ReplayStore::start(&root, "run-4", cfg).unwrap().unwrap();
    let dir_mode = fs::metadata(store.dir()).unwrap().permissions().mode() & 0o777;
    assert_eq!(dir_mode, 0o700);
    for name in ["events.jsonl", "index.html"] {
        let mode = fs::metadata(store.dir().join(name))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "{name}");
    }
    let _ = fs::remove_dir_all(&root);
}
