mod support;

use std::path::Path;
use std::time::Duration;

use gd_cli::http_client;
use gd_cli::serve::{start, ServeOptions};
use serde_json::Value;
use support::TempDir;

fn run_cli(args: &[&str]) -> Result<String, gd_cli::CliError> {
    let owned: Vec<String> = args.iter().map(|value| value.to_string()).collect();
    gd_cli::run(&owned)
}

fn start_serve(home: &Path, token: Option<String>) -> gd_cli::serve::ServeHandle {
    let no_token = token.is_none();
    start(ServeOptions {
        home: Some(home.to_path_buf()),
        port: 0,
        token,
        no_token,
        helper_disabled: true,
        ..ServeOptions::default()
    })
    .expect("start serve")
}

#[test]
fn channel_cli_attaches_claude_and_antigravity_with_json_and_text() {
    let temp = TempDir::new("channel-ok");
    let handle = start_serve(temp.path(), None);
    let url = handle.info().url.clone();

    let claude = run_cli(&["channel", "claude", "--url", &url, "--json"]).unwrap();
    let value: Value = serde_json::from_str(&claude).unwrap();
    assert_eq!(value["protocol"], "goldendive.channel.v1");
    assert_eq!(value["channel"]["type"], "claude-code");
    assert_eq!(value["channel"]["state"], "attached");
    assert_eq!(value["channel"]["standby"], false);
    assert_eq!(value["channel"]["resident"], false);
    assert_eq!(value["backend"], "queue");
    assert!(value["channel_id"].as_str().unwrap().starts_with("ch-"));
    assert!(value["handle"].as_str().unwrap().starts_with("chh_"));

    let ant = run_cli(&[
        "channel",
        "antigravity",
        "--url",
        &url,
        "--model",
        "sonnet",
        "--bridge-id",
        "b-2",
    ])
    .unwrap();
    assert!(ant.contains("attached channel"), "{ant}");
    assert!(ant.contains("(antigravity)"), "{ant}");
    assert!(ant.contains("state=attached"), "{ant}");
    assert!(ant.contains("backend=queue"), "{ant}");
    assert!(ant.contains("protocol=goldendive.channel.v1"), "{ant}");

    let json = run_cli(&[
        "channel",
        "antigravity",
        "--url",
        &url,
        "--model",
        "sonnet",
        "--bridge-id",
        "b-2",
        "--json",
    ])
    .unwrap();
    let value: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["channel"]["type"], "antigravity");
    assert_eq!(value["channel"]["model"], "sonnet");
    assert_eq!(value["channel"]["bridge_id"], "b-2");

    // The attached hub exposes the channel tools list and rejects OpenCode as a channel.
    let tools =
        http_client::get_json(&url, "/channel/tools", None, Duration::from_secs(2)).unwrap();
    assert_eq!(tools["count"], 17);
    assert!(tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .any(|tool| tool["name"] == "reply"));
    let err = run_cli(&["channel", "opencode", "--url", &url]).unwrap_err();
    assert_eq!(err.exit_code(), 2);
    assert!(!err.to_string().contains("chh_"));
    handle.shutdown().unwrap();
}

#[test]
fn channel_cli_auth_validation_and_unreachable_errors_use_stable_exit_codes() {
    let temp = TempDir::new("channel-auth");
    let secret = "c".repeat(32);
    let handle = start_serve(temp.path(), Some(secret.clone()));
    let url = handle.info().url.clone();

    let err = run_cli(&["channel", "claude", "--url", &url]).unwrap_err();
    assert_eq!(err.exit_code(), 5, "{err}");
    assert!(!err.to_string().contains(&secret));
    assert!(!err.to_json().contains(&secret));

    let wrong = "w".repeat(32);
    let err = run_cli(&["channel", "claude", "--url", &url, "--token", &wrong]).unwrap_err();
    assert_eq!(err.exit_code(), 5, "{err}");
    assert!(!err.to_string().contains(&wrong));

    let ok = run_cli(&[
        "channel", "claude", "--url", &url, "--token", &secret, "--json",
    ])
    .unwrap();
    assert!(!ok.contains(&secret));
    let value: Value = serde_json::from_str(&ok).unwrap();
    assert_eq!(value["channel"]["type"], "claude-code");
    handle.shutdown().unwrap();

    // Server is down now: structured unavailable (exit 3), never a fake success.
    let err = run_cli(&["channel", "claude", "--url", &url]).unwrap_err();
    assert_eq!(err.exit_code(), 3, "{err}");
    assert_eq!(err.code(), "unavailable");

    for (args, code) in [
        (vec!["channel"], 2),
        (vec!["channel", "claude", "--url"], 2),
        (
            vec!["channel", "claude", "--url", "https://evil.example"],
            2,
        ),
        (vec!["channel", "claude", "--timeout-ms", "abc"], 2),
        (
            vec!["channel", "claude", "--token-env", "GD_CLI_CHANNEL_UNSET"],
            2,
        ),
    ] {
        let err = run_cli(&args).unwrap_err();
        assert_eq!(err.exit_code(), code, "{args:?}: {err}");
    }
    assert!(run_cli(&["help", "channel"])
        .unwrap()
        .contains("claude|antigravity"));
    assert!(run_cli(&["channel", "antigravity", "--help"])
        .unwrap()
        .contains("OpenCode/Codex"));
}
