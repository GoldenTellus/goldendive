use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use gd_trace::{FileTraceSink, TraceEvent, TraceSink};
use serde_json::json;

static NEXT: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> PathBuf {
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    let p = std::env::temp_dir().join(format!("gd-trace-file-{}-{id}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    p
}

#[test]
fn writes_redacted_jsonl_and_rotates_capped_files() {
    let dir = temp_dir();
    let mut sink = FileTraceSink::open_with(&dir, 90, 2).unwrap();
    for i in 0..4 {
        let event = TraceEvent::new("run", i, "step", json!({"password": "secret", "i": i}));
        sink.write(&event).unwrap();
    }
    let active = sink.active_path();
    assert!(active.is_file());
    let active_text = fs::read_to_string(&active).unwrap();
    assert!(!active_text.contains("secret"));
    assert!(active_text.contains("[redacted]"));
    let rotated = dir.join("traces.1.jsonl");
    assert!(rotated.is_file());
    let all = format!("{}{}", active_text, fs::read_to_string(&rotated).unwrap());
    assert!(all.contains("[redacted]"));
    assert!(!dir.join("traces.2.jsonl").exists());

    let huge = TraceEvent::new("run", 9, "step", json!({"blob": "x".repeat(200)}));
    assert!(sink.write(&huge).is_err());
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn sets_private_permissions_and_rejects_symlinks() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir();
    let mut sink = FileTraceSink::open_with(&dir, 1024, 2).unwrap();
    sink.write(&TraceEvent::new("r", 1, "say", json!({"text": "hello"})))
        .unwrap();
    let dir_mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
    assert_eq!(dir_mode, 0o700);
    let file_mode = fs::metadata(sink.active_path())
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(file_mode, 0o600);

    let real = temp_dir();
    fs::create_dir_all(&real).unwrap();
    let link = dir.join("linked");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert!(FileTraceSink::open_with(&link, 1024, 2).is_err());
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&real);
}
