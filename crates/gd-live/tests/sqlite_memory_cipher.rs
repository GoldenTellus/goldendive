mod sqlite_memory_util;

use gd_live::{BlobDims, MemoryCipher, MemoryError, NoopCipher, SqliteMemoryStore};
use serde_json::json;
use sqlite_memory_util::{TempDir, XorCipher};

#[test]
fn noop_cipher_passes_through() {
    assert_eq!(NoopCipher.name(), "noop");
    assert_eq!(NoopCipher.version(), 1);
    assert_eq!(NoopCipher.encrypt(b"x").unwrap(), b"x");
    assert_eq!(NoopCipher.decrypt(b"x").unwrap(), b"x");
    let path = TempDir::new("plain").db_path();
    let store = SqliteMemoryStore::open(&path).unwrap();
    store
        .put_blob_with_id(
            "b",
            "frame",
            "image/jpeg",
            BlobDims::default(),
            b"plain-bytes",
        )
        .unwrap();
    store.close().unwrap();
    let conn = rusqlite::Connection::open(&path).unwrap();
    let raw: Vec<u8> = conn
        .query_row(
            "SELECT data FROM history_blobs WHERE blob_id = 'b'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(raw, b"plain-bytes");
    let store = SqliteMemoryStore::open(&path)
        .unwrap()
        .with_cipher(XorCipher::new(0x33));
    assert_eq!(
        store.get_blob("b").unwrap().unwrap().data,
        b"plain-bytes",
        "legacy plaintext blobs stay readable after enabling a cipher"
    );
    store.close().unwrap();
}

#[test]
fn cipher_encrypts_at_rest_and_requires_matching_cipher() {
    let tmp = TempDir::new("cipher");
    let path = tmp.db_path();
    let plain_blob = b"frame-payload-plaintext-9876543210".to_vec();
    let blob_id = "w/s/frame:1".to_string();
    let step = {
        let store = SqliteMemoryStore::open(&path)
            .unwrap()
            .with_cipher(XorCipher::new(0xA5));
        store
            .put_task(
                "w/s/task",
                "secret title plaintext",
                "active",
                Some(&json!({"note": "hello"})),
            )
            .unwrap();
        store
            .put_file("w/s/notes.md", "secret file plaintext")
            .unwrap();
        store
            .put_blob_with_id(
                &blob_id,
                "frame",
                "image/jpeg",
                BlobDims::new(2, 2, 4, 4),
                &plain_blob,
            )
            .unwrap();
        let step = store
            .append_history(
                "user",
                "secret summary plaintext",
                None,
                "w/s/",
                1,
                Some(&blob_id),
                None,
            )
            .unwrap();
        store.set_checkpoint("w/s/", 3).unwrap();
        store.close().unwrap();
        step
    };
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        let (title, meta, file_content, summary): (String, String, String, String) = conn
            .query_row(
                "SELECT t.title, t.meta_json, f.content, h.summary \
                 FROM tasks t, files f, history_items h \
                 WHERE t.task_id = 'w/s/task' AND f.path = 'w/s/notes.md' AND h.step_id = ?1",
                [step],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert!(title.starts_with("GENC1:") && !title.contains("secret title plaintext"));
        assert!(meta.starts_with("GENC1:"));
        assert!(
            file_content.starts_with("GENC1:") && !file_content.contains("secret file plaintext")
        );
        assert!(summary.starts_with("GENC1:") && !summary.contains("secret summary plaintext"));
        let stored_blob: Vec<u8> = conn
            .query_row(
                "SELECT data FROM history_blobs WHERE blob_id = ?1",
                [&blob_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_ne!(stored_blob, plain_blob);
        assert!(stored_blob.starts_with(b"GDMEMENC1"));
        assert!(!stored_blob
            .windows(plain_blob.len())
            .any(|w| w == plain_blob.as_slice()));
    }
    {
        let store = SqliteMemoryStore::open(&path)
            .unwrap()
            .with_cipher(XorCipher::new(0xA5));
        assert_eq!(
            store.get_task("w/s/task").unwrap().unwrap().title,
            "secret title plaintext"
        );
        assert_eq!(
            store.get_file("w/s/notes.md").unwrap().unwrap().content,
            "secret file plaintext"
        );
        assert_eq!(
            store.history_item(step).unwrap().unwrap().summary,
            "secret summary plaintext"
        );
        let blob = store.get_blob(&blob_id).unwrap().unwrap();
        assert_eq!(blob.data, plain_blob);
        assert_eq!(blob.dims, BlobDims::new(2, 2, 4, 4));
        assert_eq!(store.checkpoint_step("w/s/").unwrap(), Some(3));
        store.close().unwrap();
    }
    {
        let store = SqliteMemoryStore::open(&path)
            .unwrap()
            .with_cipher(XorCipher::new(0x11));
        assert!(matches!(
            store.get_blob(&blob_id),
            Err(MemoryError::Cipher(_))
        ));
        assert!(matches!(
            store.get_task("w/s/task"),
            Err(MemoryError::Cipher(_))
        ));
        store.close().unwrap();
    }
    {
        let store = SqliteMemoryStore::open(&path)
            .unwrap()
            .with_cipher(XorCipher::named(0xA5, "other"));
        assert!(matches!(
            store.get_blob(&blob_id),
            Err(MemoryError::CipherMismatch { .. })
        ));
        assert!(matches!(
            store.get_task("w/s/task"),
            Err(MemoryError::CipherMismatch { .. })
        ));
        store.close().unwrap();
    }
    {
        let store = SqliteMemoryStore::open(&path).unwrap();
        assert!(matches!(
            store.get_blob(&blob_id),
            Err(MemoryError::Cipher(_))
        ));
        assert!(matches!(
            store.get_task("w/s/task"),
            Err(MemoryError::Cipher(_))
        ));
        store.close().unwrap();
    }
}
