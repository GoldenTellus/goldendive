mod sqlite_memory_util;

use gd_live::{BlobDims, CheckpointState, MemoryRedactor, SqliteMemoryStore, REDACTION_MARK};
use serde_json::json;
use sqlite_memory_util::TempDir;

#[test]
fn redactor_strips_secret_patterns_and_bounds_input() {
    let redactor = MemoryRedactor::default();
    assert_eq!(redactor.redact("sk-live-1234567890abcdef"), REDACTION_MARK);
    assert_eq!(redactor.redact("Bearer abc.def.ghi"), "Bearer [REDACTED]");
    assert_eq!(redactor.redact("password=hunter2"), "password=[REDACTED]");
    assert_eq!(
        redactor.redact("password is hunter2"),
        "password is [REDACTED]"
    );
    assert_eq!(redactor.redact("密码：abc123"), "密码：[REDACTED]");
    assert_eq!(
        redactor.redact("Authorization: Bearer tok_secret"),
        "Authorization: [REDACTED]"
    );
    assert_eq!(redactor.redact("abc123def456ghi789jkl012"), REDACTION_MARK);
    assert_eq!(redactor.redact("ghp_abcdef1234567890"), REDACTION_MARK);
    assert_eq!(redactor.redact("hello world"), "hello world");
    let combined = redactor.redact(
        "key sk-live-1234567890abcdef password=hunter2 Bearer abc.def.ghi \
         密码：abc123 Authorization: Bearer tok_secret safe text",
    );
    for secret in ["sk-live", "hunter2", "abc.def.ghi", "abc123", "tok_secret"] {
        assert!(!combined.contains(secret), "leaked {secret} in {combined}");
    }
    let custom = MemoryRedactor::default().with_extra_keywords(["helper_token"]);
    assert_eq!(
        custom.redact("helper_token=abc123"),
        "helper_token=[REDACTED]"
    );
    let bounded = MemoryRedactor::new(5);
    assert_eq!(bounded.redact("0123456789"), "01234");
    assert_eq!(
        redactor.redact_json(&json!({"a": "sk-secret1234567890", "b": 1})),
        json!({"a": "[REDACTED]", "b": 1})
    );
}

#[test]
fn sqlite_redaction_never_stores_raw_secrets() {
    let tmp = TempDir::new("redact");
    let path = tmp.db_path();
    let store = SqliteMemoryStore::open(&path).unwrap();
    store
        .put_task(
            "w/r/task",
            "login sk-live-1234567890abcdef password=hunter2",
            "active",
            Some(&json!({
                "api_key": "sk-meta-1234567890",
                "note": "Bearer BearerTok999",
                "safe": "hello"
            })),
        )
        .unwrap();
    store
        .put_file(
            "w/r/notes.md",
            "password: topsecret123\ntoken ghp_abcdef1234567890\n\
             Authorization: Bearer BearerTok999\n密码：abc123value",
        )
        .unwrap();
    let blob = store
        .put_blob(
            "frame",
            "image/jpeg",
            BlobDims::default(),
            b"binary-frame-data",
        )
        .unwrap();
    let step = store
        .append_history(
            "user",
            "my password=hunter2 and sk-live-1234567890abcdef",
            Some("Bearer BearerTok999"),
            "w/r/",
            1,
            Some(&blob),
            None,
        )
        .unwrap();
    let mut checkpoint = CheckpointState::new("w/r/", step);
    checkpoint.primary_goal = Some("goal uses sk-live-1234567890abcdef".into());
    store.set_checkpoint_state(&checkpoint).unwrap();

    let task = store.get_task("w/r/task").unwrap().unwrap();
    assert!(task.title.contains(REDACTION_MARK));
    assert!(!task.title.contains("hunter2"));
    assert_eq!(task.meta["safe"], json!("hello"));
    assert_eq!(task.meta["api_key"], json!(REDACTION_MARK));
    let file = store.get_file("w/r/notes.md").unwrap().unwrap();
    assert!(file.content.contains(REDACTION_MARK));
    assert!(!file.content.contains("topsecret123"));
    let item = store.history_item(step).unwrap().unwrap();
    assert!(!item.summary.contains("hunter2"));
    assert!(!item.receipt.contains("BearerTok999"));
    assert_eq!(
        store
            .checkpoint("w/r/")
            .unwrap()
            .unwrap()
            .primary_goal
            .as_deref(),
        Some("goal uses [REDACTED]")
    );
    store.close().unwrap();

    let conn = rusqlite::Connection::open(&path).unwrap();
    let (title, meta): (String, String) = conn
        .query_row(
            "SELECT title, meta_json FROM tasks WHERE task_id = 'w/r/task'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    let file_content: String = conn
        .query_row(
            "SELECT content FROM files WHERE path = 'w/r/notes.md'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let checkpoint_content: String = conn
        .query_row(
            "SELECT content FROM files WHERE path = 'w/r/vfs/.checkpoint.json'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let (summary, receipt): (String, String) = conn
        .query_row(
            "SELECT summary, receipt FROM history_items WHERE step_id = ?1",
            [step],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    let raw_blob: Vec<u8> = conn
        .query_row(
            "SELECT data FROM history_blobs WHERE blob_id = ?1",
            [&blob],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(raw_blob, b"binary-frame-data");
    let combined =
        format!("{title}\n{meta}\n{file_content}\n{checkpoint_content}\n{summary}\n{receipt}");
    for secret in [
        "sk-live-1234567890abcdef",
        "sk-meta-1234567890",
        "hunter2",
        "topsecret123",
        "ghp_abcdef1234567890",
        "BearerTok999",
        "abc123value",
    ] {
        assert!(!combined.contains(secret), "raw secret stored: {secret}");
    }
    assert!(combined.contains(REDACTION_MARK));
}
