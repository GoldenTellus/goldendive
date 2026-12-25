mod support;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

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

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::symlink_metadata(path)
        .expect("metadata")
        .permissions()
        .mode()
        & 0o777
}

fn state_paths(home: &Path) -> StatePaths {
    StatePaths::for_home(home, PlatformKind::current())
}

fn browser_enabled(status: &Value, id: &str) -> bool {
    status["browsers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|browser| browser["id"] == id)
        .unwrap()["enabled"]
        .as_bool()
        .unwrap()
}

#[test]
fn browsers_cli_lifecycle_permissions_and_fail_closed() {
    let temp = TempDir::new("browsers-lifecycle");
    let home = temp.path();
    let paths = state_paths(home);
    let browsers_path = paths.state_dir.join("browsers.json");

    // Read-only list defaults to all enabled without creating the file.
    let listed = run_home(home, &["browsers", "list", "--json"]);
    assert_eq!(code(&listed), 0, "{}", stderr(&listed));
    let status: Value = serde_json::from_str(&stdout(&listed)).unwrap();
    assert_eq!(status["failClosed"], false);
    assert_eq!(status["firstUseAck"], false);
    assert_eq!(status["mcpBrowserControl"]["granted"], false);
    for browser in ["chrome", "chromium", "edge", "brave", "arc", "safari"] {
        assert!(browser_enabled(&status, browser), "{browser}");
    }
    assert!(!browsers_path.exists());

    // Disable writes 0600/0700 config; text list shows state.
    let disabled = run_home(home, &["browsers", "disable", "chrome", "--json"]);
    assert_eq!(code(&disabled), 0, "{}", stderr(&disabled));
    let status: Value = serde_json::from_str(&stdout(&disabled)).unwrap();
    assert!(!browser_enabled(&status, "chrome"));
    assert!(browser_enabled(&status, "safari"));
    let raw = fs::read_to_string(&browsers_path).expect("browsers.json");
    let doc: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(doc["version"], 1);
    assert_eq!(doc["browsers"]["chrome"], false);
    assert_eq!(doc["browsers"]["safari"], true);
    #[cfg(unix)]
    {
        assert_eq!(mode(&browsers_path), 0o600);
        assert_eq!(mode(&paths.state_dir), 0o700);
    }
    let text = run_home(home, &["browsers", "list"]);
    assert_eq!(code(&text), 0, "{}", stderr(&text));
    let out = stdout(&text);
    assert!(out.contains("config: ok"), "{out}");
    assert!(out.contains("chrome: disabled"), "{out}");
    assert!(out.contains("safari: enabled"), "{out}");
    assert!(out.contains("mcpBrowserControl: off"), "{out}");
    assert!(out.contains("firstUseAck: false"), "{out}");
    assert!(stderr(&text).is_empty());

    // Multiple browsers can be toggled together; invalid names fail with exit 2.
    let enabled = run_home(home, &["browsers", "enable", "chrome", "safari"]);
    assert_eq!(code(&enabled), 0, "{}", stderr(&enabled));
    assert_eq!(
        code(&run_home(home, &["browsers", "disable", "invalid"])),
        2
    );
    assert_eq!(code(&run_home(home, &["browsers", "enable"])), 2);
    assert_eq!(code(&run_home(home, &["browsers", "bogus"])), 2);
    let bad_json = run_home(home, &["browsers", "enable", "invalid", "--json"]);
    assert_eq!(code(&bad_json), 2);
    let error: Value = serde_json::from_str(&stderr(&bad_json)).unwrap();
    assert_eq!(error["error"]["code"], "invalid_args");
    assert_eq!(error["error"]["exit_code"], 2);

    // First-use ack + MCP grant/revoke.
    let ack = run_home(home, &["browsers", "ack", "--json"]);
    assert_eq!(code(&ack), 0, "{}", stderr(&ack));
    let status: Value = serde_json::from_str(&stdout(&ack)).unwrap();
    assert_eq!(status["firstUseAck"], true);
    let granted = run_home(home, &["browsers", "grant-mcp"]);
    assert_eq!(code(&granted), 0, "{}", stderr(&granted));
    assert!(stdout(&granted).contains("mcpBrowserControl: granted"));
    let listed = run_home(home, &["browsers", "list", "--json"]);
    let status: Value = serde_json::from_str(&stdout(&listed)).unwrap();
    assert_eq!(status["mcpBrowserControl"]["granted"], true);
    let revoked = run_home(home, &["browsers", "revoke-mcp-grant"]);
    assert_eq!(code(&revoked), 0, "{}", stderr(&revoked));
    assert!(stdout(&revoked).contains("mcpBrowserControl: off"));
    let extra = run_home(home, &["browsers", "ack", "chrome"]);
    assert_eq!(code(&extra), 2);

    // Corrupt config is reported fail-closed; mutating commands refuse it.
    fs::write(&browsers_path, "{corrupt").unwrap();
    let corrupt = run_home(home, &["browsers", "list", "--json"]);
    assert_eq!(code(&corrupt), 0, "{}", stderr(&corrupt));
    let status: Value = serde_json::from_str(&stdout(&corrupt)).unwrap();
    assert_eq!(status["failClosed"], true);
    assert_eq!(status["configErrorCode"], "browser_config_corrupt");
    assert_eq!(status["mcpBrowserControl"]["granted"], false);
    for browser in ["chrome", "chromium", "edge", "brave", "arc", "safari"] {
        assert!(!browser_enabled(&status, browser), "{browser}");
    }
    let text = run_home(home, &["browsers", "list"]);
    assert!(stdout(&text).contains("config: fail-closed"));
    let failed = run_home(home, &["browsers", "enable", "chrome"]);
    assert_eq!(code(&failed), 1, "{}", stderr(&failed));
    assert!(!stderr(&failed).is_empty());
    assert_eq!(fs::read_to_string(&browsers_path).unwrap(), "{corrupt");
}
