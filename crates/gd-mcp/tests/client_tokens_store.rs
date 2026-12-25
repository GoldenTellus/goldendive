use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use gd_core::AppAllowlist;
use gd_mcp::{
    hash_secret, TokenError, TokenStore, TrustStore, MAX_TOKENS, TOKENS_FILE, TRUST_FILE,
};
use serde_json::Value;

static NEXT: AtomicU64 = AtomicU64::new(1);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Self {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "gd-mcp-tokens-{}-{}-{name}",
            std::process::id(),
            id
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("temp dir");
        Self { path }
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn apps(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::symlink_metadata(path)
        .expect("metadata")
        .permissions()
        .mode()
        & 0o777
}

#[test]
fn token_store_create_schema_permissions_hash_and_one_time_secret() {
    let dir = TempDir::new("create");
    let path = dir.join("state").join(TOKENS_FILE);
    let store = TokenStore::new(&path);
    let created = store
        .create(
            "excel-bot",
            &apps(&["com.apple.calculator", "com.microsoft.Excel"]),
        )
        .unwrap();
    assert!(created.token.starts_with("gd_tok_"));
    assert_eq!(created.token.len(), "gd_tok_".len() + 64);
    assert!(created.token["gd_tok_".len()..]
        .bytes()
        .all(|byte| byte.is_ascii_hexdigit()));
    assert!(created.record.id.starts_with("tok_"));
    assert_eq!(created.record.name, "excel-bot");
    assert_eq!(
        created.record.allowed_apps,
        apps(&["com.apple.calculator", "com.microsoft.Excel"])
    );
    assert!(created.record.created_at.ends_with('Z'));

    let raw = fs::read_to_string(&path).unwrap();
    assert!(
        !raw.contains(&created.token),
        "plaintext secret must not persist"
    );
    assert!(raw.contains(&hash_secret(&created.token)));
    let doc: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(doc["version"], 1);
    assert_eq!(doc["tokens"][0]["id"], created.record.id.as_str());
    assert_eq!(doc["tokens"][0]["name"], "excel-bot");
    assert_eq!(
        doc["tokens"][0]["hash"],
        hash_secret(&created.token).as_str()
    );
    assert_eq!(
        doc["tokens"][0]["allowedApps"],
        serde_json::json!(["com.apple.calculator", "com.microsoft.Excel"])
    );
    assert!(doc["tokens"][0].get("revoked").is_none());

    #[cfg(unix)]
    {
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
    }

    let list = store.list().unwrap();
    assert_eq!(list, vec![created.record.clone()]);
    let listed = serde_json::to_string(&list).unwrap();
    assert!(!listed.contains(&created.token));
    assert!(!listed.contains("hash"));

    let grant = store.verify_secret(&created.token).unwrap().unwrap();
    assert_eq!(grant.id, created.record.id);
    assert_eq!(grant.name, "excel-bot");
    assert!(grant.allows_app("COM.APPLE.CALCULATOR"));
    assert!(!grant.allows_app("com.apple.Notes"));
    assert!(store.verify_secret("gd_tok_wrong").unwrap().is_none());
    assert!(store.verify_secret("").unwrap().is_none());
}

#[test]
fn empty_allowlist_denies_all_and_grant_revoke_are_idempotent() {
    let dir = TempDir::new("grants");
    let store = TokenStore::new(dir.join(TOKENS_FILE));
    let created = store.create("empty", &[]).unwrap();
    let grant = store.verify_secret(&created.token).unwrap().unwrap();
    assert!(grant.allowed_apps.is_empty());
    assert!(!grant.allows_app("com.apple.calculator"));
    assert!(!grant.allows_app(""));

    let updated = store
        .grant(&created.record.id, &apps(&["com.apple.calculator"]))
        .unwrap();
    assert_eq!(updated.allowed_apps, apps(&["com.apple.calculator"]));
    let again = store
        .grant("empty", &apps(&["COM.APPLE.CALCULATOR"]))
        .unwrap();
    assert_eq!(again.allowed_apps.len(), 1, "grant must be idempotent");
    let grant = store.verify_secret(&created.token).unwrap().unwrap();
    assert!(grant.allows_app("com.apple.calculator"));

    let updated = store
        .revoke_app(&created.record.id, &apps(&["com.apple.calculator"]))
        .unwrap();
    assert!(updated.allowed_apps.is_empty());
    let updated = store
        .revoke_app(&created.record.id, &apps(&["com.apple.calculator"]))
        .unwrap();
    assert!(updated.allowed_apps.is_empty());
    let grant = store.verify_secret(&created.token).unwrap().unwrap();
    assert!(!grant.allows_app("com.apple.calculator"));

    let revoked = store.revoke(&created.record.id).unwrap();
    assert!(revoked.revoked);
    assert!(store.verify_secret(&created.token).unwrap().is_none());
    let again = store.revoke(&created.record.id).unwrap();
    assert!(!again.revoked, "revoke must be idempotent");
    assert!(store.list().unwrap().is_empty());
}

#[test]
fn validation_rejects_bad_names_apps_wildcards_and_high_risk() {
    let dir = TempDir::new("validation");
    let store = TokenStore::new(dir.join(TOKENS_FILE));
    for name in ["", "   ", "bad\nname"] {
        assert!(matches!(
            store.create(name, &[]),
            Err(TokenError::InvalidArgs(_))
        ));
    }
    assert!(matches!(
        store.create(&"x".repeat(61), &[]),
        Err(TokenError::InvalidArgs(_))
    ));
    for app in ["", "   ", "bad\tapp", "*", "com.apple.*"] {
        let error = store.create("t", &apps(&[app])).unwrap_err();
        assert!(
            matches!(error, TokenError::InvalidArgs(_)),
            "{app:?}: {error:?}"
        );
    }
    let long = "a".repeat(257);
    assert!(matches!(
        store.create("t", &apps(&[&long])),
        Err(TokenError::InvalidArgs(_))
    ));
    for high_risk in ["com.apple.Terminal", "com.apple.Passwords", "pwsh.exe"] {
        let error = store.create("t", &apps(&[high_risk])).unwrap_err();
        assert!(
            matches!(error, TokenError::HighRisk(_)),
            "{high_risk}: {error:?}"
        );
    }
    let created = store
        .create("ok", &apps(&["com.apple.calculator"]))
        .unwrap();
    assert!(matches!(
        store.grant(&created.record.id, &apps(&["com.apple.Terminal"])),
        Err(TokenError::HighRisk(_))
    ));
    assert!(matches!(
        store.grant(&created.record.id, &[]),
        Err(TokenError::InvalidArgs(_))
    ));
    // Duplicate names are rejected when looked up by name.
    let second = store
        .create("ok", &apps(&["com.apple.calculator"]))
        .unwrap();
    assert_ne!(created.record.id, second.record.id);
    assert!(matches!(
        store.grant("ok", &apps(&["com.apple.Notes"])),
        Err(TokenError::InvalidArgs(_))
    ));
}

#[test]
fn token_limit_is_enforced() {
    let dir = TempDir::new("limit");
    let path = dir.join(TOKENS_FILE);
    let mut tokens = Vec::new();
    for index in 0..MAX_TOKENS {
        tokens.push(serde_json::json!({
            "id": format!("tok_{index:08x}"),
            "name": format!("t{index}"),
            "hash": hash_secret(&format!("secret-{index}")),
            "allowedApps": [],
            "createdAt": "2026-12-26T00:00:00Z",
        }));
    }
    fs::write(
        &path,
        serde_json::json!({"version": 1, "tokens": tokens}).to_string(),
    )
    .unwrap();
    let store = TokenStore::new(&path);
    assert_eq!(store.list().unwrap().len(), MAX_TOKENS);
    assert!(matches!(
        store.create("overflow", &[]),
        Err(TokenError::Limit(_))
    ));
}

#[test]
fn missing_store_is_empty_and_corrupt_store_fails_closed_with_hot_reload() {
    let dir = TempDir::new("corrupt");
    let path = dir.join(TOKENS_FILE);
    let store = TokenStore::new(&path);
    assert!(store.verify_secret("anything").unwrap().is_none());
    assert!(store.list().unwrap().is_empty());

    let created = store
        .create("bot", &apps(&["com.apple.calculator"]))
        .unwrap();
    let good = fs::read_to_string(&path).unwrap();
    assert!(store.verify_secret(&created.token).unwrap().is_some());

    for bad in [
        "{not json",
        r#"{"version":1,"tokens":[{"id":"x"}]}"#,
        r#"{"version":2,"tokens":[]}"#,
        r#"{"version":1,"tokens":[{"id":"x","name":"n","hash":"zz","allowedApps":[],"createdAt":"t"}]}"#,
        r#"{"version":1,"tokens":[{"id":"x","name":"n","hash":"0000000000000000000000000000000000000000000000000000000000000000","allowedApps":["com.apple.Terminal"],"createdAt":"t"}]}"#,
    ] {
        fs::write(&path, bad).unwrap();
        let error = store.verify_secret(&created.token).unwrap_err();
        assert!(matches!(error, TokenError::Corrupt(_)), "{bad}: {error:?}");
        assert!(matches!(store.list(), Err(TokenError::Corrupt(_))));
    }

    // Restoring a valid file hot-reloads for the same store instance.
    fs::write(&path, &good).unwrap();
    assert!(store.verify_secret(&created.token).unwrap().is_some());
    store
        .grant(&created.record.id, &apps(&["com.apple.Notes"]))
        .unwrap();
    let grant = store.verify_secret(&created.token).unwrap().unwrap();
    assert!(grant.allows_app("com.apple.Notes"));
    store
        .revoke_app(&created.record.id, &apps(&["com.apple.calculator"]))
        .unwrap();
    let grant = store.verify_secret(&created.token).unwrap().unwrap();
    assert!(!grant.allows_app("com.apple.calculator"));
    store.revoke(&created.record.id).unwrap();
    assert!(store.verify_secret(&created.token).unwrap().is_none());
}

#[cfg(unix)]
#[test]
fn symlinks_are_refused_for_tokens_and_trust() {
    use std::os::unix::fs::symlink;

    let dir = TempDir::new("symlink");
    let real = dir.join("real-tokens.json");
    let store = TokenStore::new(&real);
    let created = store
        .create("bot", &apps(&["com.apple.calculator"]))
        .unwrap();
    let link = dir.join(TOKENS_FILE);
    symlink(&real, &link).unwrap();
    let link_store = TokenStore::new(&link);
    assert!(matches!(
        link_store.verify_secret(&created.token),
        Err(TokenError::Store(_))
    ));
    assert!(matches!(
        link_store.create("x", &[]),
        Err(TokenError::Store(_))
    ));
    // The target file was not modified by the refused symlink write.
    assert!(real.exists());
    assert!(store.verify_secret(&created.token).unwrap().is_some());

    // Symlinked parent directory is refused too.
    let target_dir = dir.join("real-state");
    fs::create_dir_all(&target_dir).unwrap();
    let link_dir = dir.join("link-state");
    symlink(&target_dir, &link_dir).unwrap();
    let parent_store = TokenStore::new(link_dir.join(TOKENS_FILE));
    assert!(matches!(
        parent_store.create("x", &[]),
        Err(TokenError::Store(_))
    ));

    let real_trust = dir.join("real-trust.json");
    let trust = TrustStore::new(&real_trust);
    trust.allow(&apps(&["com.apple.calculator"])).unwrap();
    let trust_link = dir.join(TRUST_FILE);
    symlink(&real_trust, &trust_link).unwrap();
    let linked = TrustStore::new(&trust_link);
    assert!(matches!(linked.list(), Err(TokenError::Store(_))));
    assert!(matches!(
        linked.allow(&apps(&["com.apple.Notes"])),
        Err(TokenError::Store(_))
    ));
    assert!(!linked.is_trusted("com.apple.calculator"));
}

#[test]
fn trust_store_roundtrip_fail_closed_and_hot_reload() {
    let dir = TempDir::new("trust");
    let path = dir.join(TRUST_FILE);
    let store = TrustStore::new(&path);
    assert!(store.list().unwrap().is_empty());
    assert!(!store.is_trusted("com.apple.calculator"));

    let update = store
        .allow(&apps(&["com.apple.calculator", "com.microsoft.Excel"]))
        .unwrap();
    assert_eq!(
        update.trusted,
        apps(&["com.apple.calculator", "com.microsoft.Excel"])
    );
    // Idempotent allow.
    let again = store.allow(&apps(&["COM.APPLE.CALCULATOR"])).unwrap();
    assert_eq!(again.trusted.len(), 2);
    assert_eq!(
        store.list().unwrap(),
        apps(&["com.apple.calculator", "com.microsoft.Excel"])
    );
    assert!(store.is_trusted("com.apple.calculator"));
    assert!(store.is_trusted("COM.APPLE.CALCULATOR"));
    assert!(!store.is_trusted("com.apple.Notes"));
    assert!(!store.is_trusted(""));

    let allowlist = store.allowlist();
    assert!(allowlist.allows("com.apple.calculator"));
    assert!(!allowlist.allows("com.apple.Notes"));

    let update = store
        .revoke(&apps(&["com.apple.calculator", "com.apple.Notes"]))
        .unwrap();
    assert_eq!(update.removed, apps(&["com.apple.calculator"]));
    assert_eq!(store.list().unwrap(), apps(&["com.microsoft.Excel"]));
    let update = store.revoke(&apps(&["com.apple.Notes"])).unwrap();
    assert!(update.removed.is_empty(), "revoke must be idempotent");
    assert!(!allowlist.allows("com.apple.calculator"), "hot reload");

    let raw = fs::read_to_string(&path).unwrap();
    let doc: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(doc["version"], 1);
    assert_eq!(
        doc["trustedApps"],
        serde_json::json!(["com.microsoft.Excel"])
    );
    #[cfg(unix)]
    {
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
    }

    for high_risk in ["com.apple.Terminal", "com.apple.Passwords", "cmd.exe"] {
        assert!(matches!(
            store.allow(&apps(&[high_risk])),
            Err(TokenError::HighRisk(_))
        ));
    }
    assert!(matches!(store.allow(&[]), Err(TokenError::InvalidArgs(_))));
    assert!(matches!(
        store.allow(&apps(&["*"])),
        Err(TokenError::InvalidArgs(_))
    ));

    // Corrupt trust file denies everything (fail closed) until fixed.
    fs::write(&path, "{bad").unwrap();
    assert!(matches!(store.list(), Err(TokenError::Corrupt(_))));
    assert!(!store.is_trusted("com.microsoft.Excel"));
    fs::write(&path, &raw).unwrap();
    assert!(store.is_trusted("com.microsoft.Excel"));
}
