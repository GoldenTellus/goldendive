mod support;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use gd_mcp::hash_secret;
use gd_platform::{PlatformKind, StatePaths};
use serde_json::Value;
use support::TempDir;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_goldendive")
}

fn run_home(home: &Path, args: &[&str]) -> Output {
    let mut cmd = Command::new(bin());
    cmd.args(args)
        .env("HOME", home)
        .env_remove("GOLDENDIVE_MCP_TOKEN")
        .env_remove("GOLDENDIVE_HELPER_TOKEN")
        .env_remove("GOLDENDIVE_HELPER_SOCKET");
    if cfg!(windows) {
        cmd.env("USERPROFILE", home);
    }
    cmd.output().expect("run goldendive")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn code(output: &Output) -> i32 {
    output.status.code().expect("exit code")
}

fn state_paths(home: &Path) -> StatePaths {
    StatePaths::for_home(home, PlatformKind::current())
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
fn token_cli_lifecycle_hashes_at_rest_and_never_lists_secrets() {
    let temp = TempDir::new("token-lifecycle");
    let home = temp.path();
    let paths = state_paths(home);
    let tokens_path = paths.state_dir.join("tokens.json");

    // Text create prints the secret exactly once.
    let created = run_home(
        home,
        &[
            "token",
            "create",
            "excel-bot",
            "--app",
            "com.apple.calculator",
            "--app",
            "com.microsoft.Excel",
        ],
    );
    assert_eq!(code(&created), 0, "{}", stderr(&created));
    let out = stdout(&created);
    assert!(out.contains("created: tok_"), "{out}");
    assert!(out.contains("excel-bot"), "{out}");
    assert!(
        out.contains("com.apple.calculator, com.microsoft.Excel"),
        "{out}"
    );
    let secret = out
        .lines()
        .find_map(|line| line.strip_prefix("token:   "))
        .expect("token line")
        .trim()
        .to_string();
    assert!(secret.starts_with("gd_tok_"));
    assert_eq!(secret.len(), "gd_tok_".len() + 64);
    assert!(stderr(&created).is_empty());

    let raw = fs::read_to_string(&tokens_path).expect("tokens.json");
    assert!(
        !raw.contains(&secret),
        "plaintext secret must not be stored"
    );
    assert!(raw.contains(&hash_secret(&secret)));
    let doc: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(doc["version"], 1);
    assert_eq!(doc["tokens"][0]["name"], "excel-bot");
    assert_eq!(doc["tokens"][0]["hash"], hash_secret(&secret).as_str());
    #[cfg(unix)]
    {
        assert_eq!(mode(&tokens_path), 0o600);
        assert_eq!(mode(&paths.state_dir), 0o700);
    }
    let id = doc["tokens"][0]["id"].as_str().unwrap().to_string();

    // JSON create includes the one-time secret field and no hash.
    let created_json = run_home(
        home,
        &[
            "token",
            "create",
            "notes-bot",
            "--app",
            "com.apple.Notes",
            "--json",
        ],
    );
    assert_eq!(code(&created_json), 0, "{}", stderr(&created_json));
    let value: Value = serde_json::from_str(&stdout(&created_json)).unwrap();
    let second_secret = value["token"].as_str().unwrap().to_string();
    assert!(second_secret.starts_with("gd_tok_"));
    assert!(value.get("hash").is_none());
    assert_eq!(value["name"], "notes-bot");
    assert_eq!(value["allowedApps"], serde_json::json!(["com.apple.Notes"]));
    assert!(value["id"].as_str().unwrap().starts_with("tok_"));
    assert!(value["createdAt"].as_str().unwrap().ends_with('Z'));

    // List text and JSON never contain secrets or hashes.
    let list = run_home(home, &["token", "list"]);
    assert_eq!(code(&list), 0, "{}", stderr(&list));
    let listed = stdout(&list);
    assert!(listed.contains(&id), "{listed}");
    assert!(listed.contains("excel-bot"));
    assert!(listed.contains("notes-bot"));
    assert!(!listed.contains(&secret));
    assert!(!listed.contains(&second_secret));
    assert!(!listed.contains("hash"));

    let list_json = run_home(home, &["token", "list", "--json"]);
    assert_eq!(code(&list_json), 0, "{}", stderr(&list_json));
    let text = stdout(&list_json);
    assert!(!text.contains(&secret) && !text.contains(&second_secret));
    assert!(!text.contains("hash"));
    let array: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(array.as_array().unwrap().len(), 2);
    for token in array.as_array().unwrap() {
        let keys: Vec<&String> = token.as_object().unwrap().keys().collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(sorted, vec!["allowedApps", "createdAt", "id", "name"]);
    }

    // grant/revoke-app support positional apps and are idempotent.
    let grant = run_home(home, &["token", "grant", id.as_str(), "com.apple.Notes"]);
    assert_eq!(code(&grant), 0, "{}", stderr(&grant));
    assert!(stdout(&grant).contains("com.apple.calculator"));
    assert!(stdout(&grant).contains("com.apple.Notes"));
    let grant_again = run_home(home, &["token", "grant", id.as_str(), "com.apple.Notes"]);
    assert_eq!(code(&grant_again), 0, "{}", stderr(&grant_again));
    let list_json = run_home(home, &["token", "list", "--json"]);
    let array: Value = serde_json::from_str(&stdout(&list_json)).unwrap();
    let first = array
        .as_array()
        .unwrap()
        .iter()
        .find(|token| token["id"] == id.as_str())
        .unwrap();
    assert_eq!(
        first["allowedApps"],
        serde_json::json!([
            "com.apple.calculator",
            "com.microsoft.Excel",
            "com.apple.Notes"
        ])
    );

    let revoke_app = run_home(
        home,
        &[
            "token",
            "revoke-app",
            id.as_str(),
            "com.apple.Notes",
            "com.apple.Notes",
        ],
    );
    assert_eq!(code(&revoke_app), 0, "{}", stderr(&revoke_app));
    let list_json = run_home(home, &["token", "list", "--json"]);
    let array: Value = serde_json::from_str(&stdout(&list_json)).unwrap();
    let first = array
        .as_array()
        .unwrap()
        .iter()
        .find(|token| token["id"] == id.as_str())
        .unwrap();
    assert_eq!(
        first["allowedApps"],
        serde_json::json!(["com.apple.calculator", "com.microsoft.Excel"])
    );

    // revoke removes the token and is idempotent.
    let revoke = run_home(home, &["token", "revoke", id.as_str()]);
    assert_eq!(code(&revoke), 0, "{}", stderr(&revoke));
    assert!(stdout(&revoke).contains("revoked: tok_"));
    let list_json = run_home(home, &["token", "list", "--json"]);
    let array: Value = serde_json::from_str(&stdout(&list_json)).unwrap();
    assert_eq!(array.as_array().unwrap().len(), 1);
    assert!(array
        .as_array()
        .unwrap()
        .iter()
        .all(|token| token["id"] != id.as_str()));
    let again = run_home(home, &["token", "revoke", id.as_str()]);
    assert_eq!(code(&again), 0, "{}", stderr(&again));
    let json_again = run_home(home, &["token", "revoke", id.as_str(), "--json"]);
    assert_eq!(code(&json_again), 0);
    let value: Value = serde_json::from_str(&stdout(&json_again)).unwrap();
    assert_eq!(value["revoked"], false);
}

#[test]
fn token_cli_rejects_invalid_args_high_risk_and_corrupt_store() {
    let temp = TempDir::new("token-invalid");
    let home = temp.path();
    let paths = state_paths(home);
    let tokens_path = paths.state_dir.join("tokens.json");

    let cases: Vec<Vec<&str>> = vec![
        vec!["token"],
        vec!["token", "bogus"],
        vec!["token", "create"],
        vec!["token", "create", ""],
        vec!["token", "create", "ok", "--app"],
        vec!["token", "create", "ok", "--bogus"],
        vec!["token", "grant", "tok_x"],
        vec!["token", "revoke"],
        vec!["token", "list", "extra"],
    ];
    for args in cases {
        let out = run_home(home, &args);
        assert_eq!(code(&out), 2, "{args:?}: {}", stderr(&out));
        assert!(!stderr(&out).is_empty(), "{args:?}");
    }
    for name in [
        "bad\nname",
        "0123456789012345678901234567890123456789012345678901234567890",
    ] {
        let out = run_home(home, &["token", "create", name]);
        assert_eq!(code(&out), 2, "{name:?}: {}", stderr(&out));
    }
    for app in [
        "*",
        "com.apple.*",
        "com.apple.Terminal",
        "com.apple.Passwords",
    ] {
        let out = run_home(home, &["token", "create", "bot", "--app", app]);
        assert_eq!(code(&out), 2, "{app}: {}", stderr(&out));
        if app.contains("Terminal") || app.contains("Passwords") {
            assert!(stderr(&out).contains("high risk"), "{}", stderr(&out));
        }
    }
    let empty = run_home(home, &["token", "create", "no-apps", "--json"]);
    assert_eq!(code(&empty), 0, "{}", stderr(&empty));
    let value: Value = serde_json::from_str(&stdout(&empty)).unwrap();
    assert_eq!(value["allowedApps"], serde_json::json!([]));
    let id = value["id"].as_str().unwrap().to_string();
    for args in [
        vec!["token", "grant", id.as_str(), "com.apple.Terminal"],
        vec!["token", "revoke-app", id.as_str(), "*"],
        vec!["token", "grant", "tok_missing", "com.apple.Notes"],
    ] {
        let out = run_home(home, &args);
        assert_eq!(code(&out), 2, "{args:?}: {}", stderr(&out));
    }

    // Corrupt store: list/create fail closed with exit 1 and no secret output.
    fs::write(&tokens_path, "{bad").unwrap();
    let list = run_home(home, &["token", "list"]);
    assert_eq!(code(&list), 1, "{}", stderr(&list));
    assert!(stderr(&list).contains("invalid tokens file"));
    let create = run_home(home, &["token", "create", "new"]);
    assert_eq!(code(&create), 1);
    assert_eq!(fs::read_to_string(&tokens_path).unwrap(), "{bad");
    let list_json = run_home(home, &["token", "list", "--json"]);
    assert_eq!(code(&list_json), 1);
    let err: Value = serde_json::from_str(&stderr(&list_json)).unwrap();
    assert_eq!(err["error"]["exit_code"], 1);
}

#[test]
fn trust_cli_lifecycle_and_fail_closed_file() {
    let temp = TempDir::new("trust-cli");
    let home = temp.path();
    let paths = state_paths(home);
    let trust_path = paths.state_dir.join("trust.json");

    let list = run_home(home, &["trust", "list"]);
    assert_eq!(code(&list), 0, "{}", stderr(&list));
    assert!(stdout(&list).contains("no trusted apps"));
    let list_json = run_home(home, &["trust", "list", "--json"]);
    assert_eq!(code(&list_json), 0);
    assert_eq!(stdout(&list_json).trim(), "[]");

    let allow = run_home(
        home,
        &[
            "trust",
            "allow",
            "com.apple.calculator",
            "com.microsoft.Excel",
        ],
    );
    assert_eq!(code(&allow), 0, "{}", stderr(&allow));
    assert!(stdout(&allow).contains("allowed: com.apple.calculator"));
    assert!(stdout(&allow).contains("allowed: com.microsoft.Excel"));
    let text = fs::read_to_string(&trust_path).unwrap();
    let doc: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(doc["version"], 1);
    assert_eq!(
        doc["trustedApps"],
        serde_json::json!(["com.apple.calculator", "com.microsoft.Excel"])
    );
    #[cfg(unix)]
    {
        assert_eq!(mode(&trust_path), 0o600);
        assert_eq!(mode(&paths.state_dir), 0o700);
    }

    let listed = run_home(home, &["trust", "list"]);
    assert_eq!(
        stdout(&listed).trim(),
        "com.apple.calculator\ncom.microsoft.Excel"
    );
    let listed_json = run_home(home, &["trust", "list", "--json"]);
    assert_eq!(
        serde_json::from_str::<Value>(&stdout(&listed_json)).unwrap(),
        serde_json::json!(["com.apple.calculator", "com.microsoft.Excel"])
    );

    for args in [
        vec!["trust", "allow"],
        vec!["trust", "revoke"],
        vec!["trust", "allow", "com.apple.Terminal"],
        vec!["trust", "allow", "com.apple.Passwords"],
        vec!["trust", "allow", "*"],
        vec!["trust", "--bogus"],
        vec!["trust", "bogus"],
        vec!["trust", "list", "extra"],
    ] {
        let out = run_home(home, &args);
        assert_eq!(code(&out), 2, "{args:?}: {}", stderr(&out));
    }

    let revoke = run_home(
        home,
        &["trust", "revoke", "com.apple.calculator", "com.apple.Notes"],
    );
    assert_eq!(code(&revoke), 0, "{}", stderr(&revoke));
    let out = stdout(&revoke);
    assert!(out.contains("revoked: com.apple.calculator"), "{out}");
    assert!(out.contains("com.apple.Notes was not allowed"), "{out}");
    let listed_json = run_home(home, &["trust", "list", "--json"]);
    assert_eq!(
        serde_json::from_str::<Value>(&stdout(&listed_json)).unwrap(),
        serde_json::json!(["com.microsoft.Excel"])
    );
    let revoke_json = run_home(home, &["trust", "revoke", "--json", "com.microsoft.Excel"]);
    assert_eq!(code(&revoke_json), 0, "{}", stderr(&revoke_json));
    let value: Value = serde_json::from_str(&stdout(&revoke_json)).unwrap();
    assert_eq!(value["revoked"], serde_json::json!(["com.microsoft.Excel"]));
    assert_eq!(value["trustedApps"], serde_json::json!([]));

    // Corrupt trust file fails closed and is left untouched by writes.
    fs::write(&trust_path, "{bad").unwrap();
    let list = run_home(home, &["trust", "list"]);
    assert_eq!(code(&list), 1, "{}", stderr(&list));
    assert!(stderr(&list).contains("invalid trust file"));
    let allow = run_home(home, &["trust", "allow", "com.apple.Notes"]);
    assert_eq!(code(&allow), 1);
    assert_eq!(fs::read_to_string(&trust_path).unwrap(), "{bad");
}
