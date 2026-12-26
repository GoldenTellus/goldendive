use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{TraceSettingsService, MAX_TAIL_BYTES};

static NEXT_TEMP: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_TEMP.fetch_add(1, Ordering::SeqCst);
        let path = PathBuf::from(format!(
            "/tmp/gd-traces-settings-{}-{label}-{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        Self(path)
    }

    fn dir(&self) -> PathBuf {
        self.0.join("traces")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn event_line(seq: u64, kind: &str, data: serde_json::Value) -> String {
    serde_json::json!({
        "ts": 1700000000 + seq,
        "run_id": "run-1",
        "seq": seq,
        "kind": kind,
        "data": data
    })
    .to_string()
}

#[test]
fn missing_trace_dir_is_read_only_missing_view() {
    let temp = TempDir::new("missing");
    let service = TraceSettingsService::with_dir(temp.dir());
    let view = service.view(None);
    assert_eq!(view.state, "missing");
    assert!(!view.exists);
    assert!(view.events.is_empty());
    assert!(!temp.dir().exists());
}

#[test]
fn lists_trace_files_and_newest_redacted_events() {
    let temp = TempDir::new("events");
    let dir = temp.dir();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let lines = [
        event_line(1, "first", serde_json::json!({"ok": true})),
        event_line(
            2,
            "secret",
            serde_json::json!({"token": "tok-should-redact", "text": "private", "keep": 1}),
        ),
        event_line(3, "third", serde_json::json!({"obs": "x"})),
    ]
    .join("\n");
    std::fs::write(dir.join("traces.jsonl"), format!("{lines}\n")).unwrap();
    std::fs::write(dir.join("traces.1.jsonl"), b"{}\n").unwrap();
    std::fs::write(dir.join("notes.txt"), b"ignored").unwrap();
    let service = TraceSettingsService::with_dir(&dir);
    let view = service.view(Some(2));
    assert_eq!(view.state, "ok");
    assert!(view.exists);
    assert_eq!(view.files.len(), 2);
    assert!(view.files.iter().any(|f| f.name == "traces.1.jsonl"));
    assert!(view.total_bytes > 0);
    assert_eq!(view.events.len(), 2);
    assert_eq!(view.events[0].seq, 2);
    assert_eq!(view.events[1].seq, 3);
    let json = serde_json::to_string(&view.events).unwrap();
    assert!(!json.contains("tok-should-redact"));
    assert!(!json.contains("private"));
    assert!(json.contains("[redacted]"));
}

#[test]
fn huge_trace_file_reads_only_tail_and_marks_truncated() {
    let temp = TempDir::new("tail");
    let dir = temp.dir();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut body = Vec::new();
    let filler = event_line(1, "filler", serde_json::json!({"pad": "x".repeat(200)}));
    while (body.len() as u64) < MAX_TAIL_BYTES + 1024 {
        body.extend_from_slice(filler.as_bytes());
        body.push(b'\n');
    }
    let last = event_line(99, "last", serde_json::json!({"done": true}));
    body.extend_from_slice(last.as_bytes());
    body.push(b'\n');
    std::fs::write(dir.join("traces.jsonl"), body).unwrap();
    let view = TraceSettingsService::with_dir(&dir).view(Some(5));
    assert_eq!(view.state, "ok");
    assert!(view.truncated);
    assert!(!view.events.is_empty());
    assert_eq!(view.events.last().unwrap().seq, 99);
}

#[test]
fn symlink_trace_dir_or_file_fails_closed() {
    let temp = TempDir::new("symlink");
    let real = temp.0.join("real");
    std::fs::create_dir_all(&real).unwrap();
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::os::unix::fs::symlink(&real, temp.dir()).unwrap();
    let service = TraceSettingsService::with_dir(temp.dir());
    let view = service.view(None);
    assert_eq!(view.state, "invalid");
    assert!(view.error.unwrap_or_default().contains("symlink"));

    let dir2 = temp.0.join("traces2");
    std::fs::create_dir_all(&dir2).unwrap();
    std::fs::set_permissions(&dir2, std::fs::Permissions::from_mode(0o700)).unwrap();
    let target = temp.0.join("target.jsonl");
    std::fs::write(&target, b"{}\n").unwrap();
    std::os::unix::fs::symlink(&target, dir2.join("traces.jsonl")).unwrap();
    let view = TraceSettingsService::with_dir(&dir2).view(None);
    assert_eq!(view.state, "invalid");
    assert!(view.error.unwrap_or_default().contains("regular file"));
}
