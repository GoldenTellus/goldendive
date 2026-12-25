mod sqlite_memory_util;

#[cfg(unix)]
#[test]
fn db_path_sets_private_permissions_and_rejects_symlinks() {
    use std::os::unix::fs::{symlink, PermissionsExt};

    use gd_live::{MemoryError, SqliteMemoryStore};
    use sqlite_memory_util::TempDir;

    let tmp = TempDir::new("path");
    let nested = tmp.join("private/sub/memory.sqlite");
    let store = SqliteMemoryStore::open(&nested).unwrap();
    let file_mode = std::fs::metadata(&nested).unwrap().permissions().mode() & 0o777;
    assert_eq!(file_mode, 0o600);
    let parent = nested.parent().unwrap();
    let parent_mode = std::fs::metadata(parent).unwrap().permissions().mode() & 0o777;
    assert_eq!(parent_mode, 0o700);
    let top_mode = std::fs::metadata(tmp.join("private"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(top_mode, 0o700);

    let target = tmp.join("real.sqlite");
    std::fs::write(&target, b"").unwrap();
    let link = tmp.join("link.sqlite");
    symlink(&target, &link).unwrap();
    let err = SqliteMemoryStore::open(&link).unwrap_err();
    assert!(matches!(err, MemoryError::Symlink(_)));

    let real_dir = tmp.join("realdir");
    std::fs::create_dir(&real_dir).unwrap();
    let link_dir = tmp.join("linkdir");
    symlink(&real_dir, &link_dir).unwrap();
    let err = SqliteMemoryStore::open(link_dir.join("memory.sqlite")).unwrap_err();
    assert!(matches!(err, MemoryError::Symlink(_)));

    store.close().unwrap();
}
