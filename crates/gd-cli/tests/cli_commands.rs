mod support;

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use gd_cli::http_client;
use gd_platform::{PlatformKind, StatePaths};
use serde_json::{json, Value};
use support::TempDir;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_goldendive")
}

fn run_bin_with(home: Option<&Path>, args: &[&str], envs: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(bin());
    cmd.args(args)
        .env_remove("GOLDENDIVE_MCP_TOKEN")
        .env_remove("GOLDENDIVE_HELPER_TOKEN")
        .env_remove("GOLDENDIVE_HELPER_SOCKET")
        .env_remove("GOLDENDIVE_UPDATE_MANIFEST_URL");
    if let Some(home) = home {
        cmd.env("HOME", home);
        if cfg!(windows) {
            cmd.env("USERPROFILE", home);
        }
    }
    for (key, value) in envs {
        cmd.env(key, value);
    }
    cmd.output().expect("run goldendive binary")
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

#[test]
fn help_version_and_exit_codes_for_all_commands() {
    let help = run_bin_with(None, &["--help"], &[]);
    assert_eq!(code(&help), 0);
    assert!(stdout(&help).contains("usage: goldendive <command>"));

    let version = run_bin_with(None, &["--version"], &[]);
    assert_eq!(code(&version), 0);
    assert!(stdout(&version).contains("goldendive"));

    let version_long = run_bin_with(None, &["version"], &[]);
    assert_eq!(code(&version_long), 0);
    assert!(stdout(&version_long).contains("goldendive"));

    for cmd in [
        "status", "doctor", "serve", "mcp", "run", "stop", "traces", "logs", "queue", "models",
        "token", "trust", "browsers", "update",
    ] {
        let out = run_bin_with(None, &[cmd, "--help"], &[]);
        assert_eq!(code(&out), 0, "{cmd}: {}", stderr(&out));
        assert!(stdout(&out).contains("usage: goldendive"), "{cmd}");
    }
    let topic = run_bin_with(None, &["help", "queue"], &[]);
    assert_eq!(code(&topic), 0);
    assert!(stdout(&topic).contains("goldendive queue"));

    let unknown = run_bin_with(None, &["bogus"], &[]);
    assert_eq!(code(&unknown), 2);
    assert!(stderr(&unknown).contains("unknown command: bogus"));
    let unknown_topic = run_bin_with(None, &["help", "bogus"], &[]);
    assert_eq!(code(&unknown_topic), 2);

    let bad_cases: Vec<(&str, Vec<&str>)> = vec![
        ("status", vec!["status", "--bogus"]),
        ("doctor", vec!["doctor", "--bogus"]),
        ("serve", vec!["serve", "--port", "x"]),
        ("mcp", vec!["mcp", "--bogus"]),
        ("run", vec!["run"]),
        ("stop", vec!["stop", "--bogus"]),
        ("traces", vec!["traces", "--limit", "0"]),
        ("logs", vec!["logs", "--lines", "0"]),
        ("queue", vec!["queue", "--bogus"]),
        ("models", vec!["models", "--bogus"]),
        ("token", vec!["token", "bogus"]),
        ("trust", vec!["trust", "--bogus"]),
        ("browsers", vec!["browsers", "--bogus"]),
        ("update", vec!["update", "bogus"]),
    ];
    for (name, args) in bad_cases {
        let out = run_bin_with(None, &args, &[]);
        assert_eq!(code(&out), 2, "{name}: {}", stderr(&out));
        assert!(!stderr(&out).is_empty(), "{name}");
    }

    let json_error = run_bin_with(None, &["queue", "--bogus", "--json"], &[]);
    assert_eq!(code(&json_error), 2);
    let parsed: Value = serde_json::from_str(&stderr(&json_error)).expect("json error on stderr");
    assert_eq!(parsed["error"]["exit_code"], 2);
    assert_eq!(parsed["error"]["code"], "invalid_args");

    let apply = run_bin_with(None, &["update", "apply"], &[]);
    assert_eq!(code(&apply), 3);
    assert!(stderr(&apply).contains("not implemented"));
}

#[test]
fn status_doctor_and_models_use_temp_config_and_never_print_keys() {
    let temp = TempDir::new("config");
    let cfg_dir = StatePaths::for_home(temp.path(), PlatformKind::current()).config_dir;
    std::fs::create_dir_all(&cfg_dir).unwrap();
    let cfg_path = cfg_dir.join("config.json");
    std::fs::write(
        &cfg_path,
        r#"{"provider":"demo","poll_ms":321,"traces":true,"allowed_providers":["demo"],"providers":[{"name":"demo","base_url":"https://example.test/v1","model":"demo-model","api_key_env":"GD_CLI_BIN_TEST_KEY","convention":"pixels"}]}"#,
    )
    .unwrap();
    let home = temp.path().to_string_lossy().into_owned();
    let secret = "sk-bin-test-super-secret";
    let envs = [("GD_CLI_BIN_TEST_KEY", secret)];

    let status = run_bin_with(
        Some(temp.path()),
        &["status", "--home", &home, "--json"],
        &envs,
    );
    assert_eq!(code(&status), 0);
    let value: Value = serde_json::from_str(&stdout(&status)).unwrap();
    assert_eq!(value["protocol"], "goldendive.protocol.v1");
    assert_eq!(value["config_loaded"], true);
    assert_eq!(value["provider_count"], 1);
    assert!(!stdout(&status).contains(secret));

    let doctor = run_bin_with(
        Some(temp.path()),
        &["doctor", "--home", &home, "--json"],
        &envs,
    );
    assert_eq!(code(&doctor), 0);
    let value: Value = serde_json::from_str(&stdout(&doctor)).unwrap();
    assert_eq!(value["config"]["status"], "ok");
    assert_eq!(value["config"]["providers"][0]["key_configured"], true);
    assert!(!stdout(&doctor).contains(secret));

    let models = run_bin_with(
        Some(temp.path()),
        &["models", "--home", &home, "--json"],
        &envs,
    );
    assert_eq!(code(&models), 0);
    let value: Value = serde_json::from_str(&stdout(&models)).unwrap();
    assert_eq!(value["count"], 1);
    assert_eq!(value["providers"][0]["model"], "demo-model");
    assert_eq!(value["providers"][0]["key_configured"], true);
    assert!(!stdout(&models).contains(secret));

    let config = run_bin_with(
        Some(temp.path()),
        &["models", "config", "--home", &home, "--json"],
        &envs,
    );
    assert_eq!(code(&config), 0);
    let value: Value = serde_json::from_str(&stdout(&config)).unwrap();
    assert_eq!(value["poll_ms"], 321);
    assert_eq!(value["traces"], true);
    assert!(!stdout(&config).contains(secret));

    let text = run_bin_with(Some(temp.path()), &["models", "--home", &home], &envs);
    assert_eq!(code(&text), 0);
    assert!(stdout(&text).contains("provider=demo model=demo-model"));
    assert!(!stdout(&text).contains(secret));

    std::fs::write(&cfg_path, "{bad").unwrap();
    let invalid = run_bin_with(Some(temp.path()), &["models", "--home", &home], &[]);
    assert_eq!(code(&invalid), 1);
    assert!(stderr(&invalid).contains("config error"));
    let doctor_bad = run_bin_with(
        Some(temp.path()),
        &["doctor", "--home", &home, "--json"],
        &[],
    );
    assert_eq!(code(&doctor_bad), 0);
    let value: Value = serde_json::from_str(&stdout(&doctor_bad)).unwrap();
    assert_eq!(value["config"]["status"], "invalid");
}

#[test]
fn traces_and_logs_read_redacted_temp_trace_dir() {
    let temp = TempDir::new("traces");
    let trace_dir = temp.join("traces");
    std::fs::create_dir_all(&trace_dir).unwrap();
    let mut lines = String::new();
    for i in 1..=3u64 {
        let event = json!({
            "ts": i,
            "run_id": "r1",
            "seq": i,
            "kind": "say",
            "data": {"text": format!("secret-{i}"), "token": "secret-token-value", "n": i},
        });
        lines.push_str(&event.to_string());
        lines.push('\n');
    }
    std::fs::write(trace_dir.join("traces.jsonl"), lines).unwrap();
    let dir = trace_dir.to_string_lossy().into_owned();

    let show = run_bin_with(None, &["traces", "--dir", &dir, "--json"], &[]);
    assert_eq!(code(&show), 0);
    let events: Vec<Value> = serde_json::from_str(&stdout(&show)).unwrap();
    assert_eq!(events.len(), 3);
    assert_eq!(events[0]["data"]["text"], "[redacted]");
    assert_eq!(events[0]["data"]["token"], "[redacted]");
    assert!(!stdout(&show).contains("secret-1"));
    assert!(!stdout(&show).contains("secret-token-value"));

    let path = run_bin_with(None, &["traces", "path", "--dir", &dir], &[]);
    assert_eq!(code(&path), 0);
    assert_eq!(stdout(&path).trim(), dir);

    let logs = run_bin_with(
        None,
        &["logs", "--dir", &dir, "--lines", "2", "--json"],
        &[],
    );
    assert_eq!(code(&logs), 0);
    let events: Vec<Value> = serde_json::from_str(&stdout(&logs)).unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["seq"], 2);
    assert_eq!(events[1]["seq"], 3);
    assert_eq!(events[0]["data"]["text"], "[redacted]");
    assert!(!stdout(&logs).contains("secret-2"));

    let logs_text = run_bin_with(None, &["logs", "--dir", &dir, "--lines", "1"], &[]);
    assert_eq!(code(&logs_text), 0);
    assert!(stdout(&logs_text).contains("logs: 1 event(s)"));
    assert!(stdout(&logs_text).contains("seq=3"));

    let empty = TempDir::new("empty-traces");
    let none = run_bin_with(
        None,
        &["logs", "--dir", &empty.path().to_string_lossy()],
        &[],
    );
    assert_eq!(code(&none), 0);
    assert!(stdout(&none).contains("logs: none"));
}

#[test]
fn queue_commands_work_on_temp_persisted_dir() {
    let temp = TempDir::new("queue");
    let dir = temp.join("live");
    let dir = dir.to_string_lossy().into_owned();
    let base = ["queue", "--kind", "live", "--dir", &dir];

    let enqueue_a = run_bin_with(
        None,
        &[&base[..], &["enqueue", "first", "--id", "a", "--json"]].concat(),
        &[],
    );
    assert_eq!(code(&enqueue_a), 0, "{}", stderr(&enqueue_a));
    let value: Value = serde_json::from_str(&stdout(&enqueue_a)).unwrap();
    assert_eq!(value["enqueued"]["id"], "a");

    let enqueue_b = run_bin_with(
        None,
        &[
            &base[..],
            &[
                "enqueue",
                "second",
                "--id",
                "b",
                "--priority",
                "high",
                "--app",
                "Notes",
            ],
        ]
        .concat(),
        &[],
    );
    assert_eq!(code(&enqueue_b), 0, "{}", stderr(&enqueue_b));

    let list = run_bin_with(None, &[&base[..], &["list", "--json"]].concat(), &[]);
    assert_eq!(code(&list), 0);
    let value: Value = serde_json::from_str(&stdout(&list)).unwrap();
    assert_eq!(value["kind"], "live");
    assert_eq!(value["count"], 2);
    assert_eq!(value["slots"][0]["id"], "b");
    assert_eq!(value["slots"][1]["id"], "a");
    assert_eq!(value["slots"][0]["app"], "notes");

    let status = run_bin_with(None, &[&base[..], &["status", "--json"]].concat(), &[]);
    assert_eq!(code(&status), 0);
    let value: Value = serde_json::from_str(&stdout(&status)).unwrap();
    assert_eq!(value["counts"]["queued"], 2);
    assert_eq!(value["waiting"][0]["id"], "b");
    assert!(value["holder"].is_null());

    let steer = run_bin_with(None, &[&base[..], &["steer", "a", "--json"]].concat(), &[]);
    assert_eq!(code(&steer), 0);
    let value: Value = serde_json::from_str(&stdout(&steer)).unwrap();
    assert_eq!(value["outcome"], "queued");
    assert_eq!(value["position"], 1);

    let abort = run_bin_with(None, &[&base[..], &["abort", "a", "--json"]].concat(), &[]);
    assert_eq!(code(&abort), 0);
    let value: Value = serde_json::from_str(&stdout(&abort)).unwrap();
    assert_eq!(value["outcome"], "aborted_queued");

    let duplicate = run_bin_with(
        None,
        &[&base[..], &["enqueue", "dup", "--id", "b"]].concat(),
        &[],
    );
    assert_eq!(code(&duplicate), 4, "{}", stderr(&duplicate));

    let missing = run_bin_with(None, &[&base[..], &["abort", "missing"]].concat(), &[]);
    assert_eq!(code(&missing), 1);
    assert!(stderr(&missing).contains("not_found"));

    let bad_priority = run_bin_with(
        None,
        &[&base[..], &["enqueue", "x", "--priority", "urgent"]].concat(),
        &[],
    );
    assert_eq!(code(&bad_priority), 2);

    let bad_id = run_bin_with(
        None,
        &[&base[..], &["enqueue", "x", "--id", "bad/id"]].concat(),
        &[],
    );
    assert_eq!(code(&bad_id), 2, "{}", stderr(&bad_id));

    let abort_all = run_bin_with(None, &[&base[..], &["abort-all", "--json"]].concat(), &[]);
    assert_eq!(code(&abort_all), 0);
    let value: Value = serde_json::from_str(&stdout(&abort_all)).unwrap();
    assert_eq!(value["aborted"], 1);

    let empty_list = run_bin_with(None, &[&base[..], &["list", "--json"]].concat(), &[]);
    assert_eq!(code(&empty_list), 0);
    let value: Value = serde_json::from_str(&stdout(&empty_list)).unwrap();
    assert_eq!(value["count"], 0);
}

#[test]
fn update_local_commands_and_consent_safe_network_requirement() {
    let temp = TempDir::new("update");
    let home = temp.path().to_string_lossy().into_owned();

    let status = run_bin_with(
        Some(temp.path()),
        &["update", "status", "--home", &home, "--json"],
        &[],
    );
    assert_eq!(code(&status), 0);
    let value: Value = serde_json::from_str(&stdout(&status)).unwrap();
    assert_eq!(value["command"], "status");
    assert_eq!(value["network_attempted"], false);
    assert_eq!(value["apply_supported"], false);

    let check = run_bin_with(
        Some(temp.path()),
        &["update", "check", "--home", &home, "--json"],
        &[],
    );
    assert_eq!(code(&check), 0);
    let value: Value = serde_json::from_str(&stdout(&check)).unwrap();
    assert_eq!(value["mode"], "local");
    assert_eq!(value["network_attempted"], false);
    assert!(value["update_available"].is_null());

    let plan = run_bin_with(
        Some(temp.path()),
        &["update", "plan", "--home", &home, "--json"],
        &[],
    );
    assert_eq!(code(&plan), 0);
    let value: Value = serde_json::from_str(&stdout(&plan)).unwrap();
    assert_eq!(value["requires_consent"], true);
    assert_eq!(value["apply_supported"], false);
    assert!(value["rollback_steps"].as_array().unwrap().len() >= 3);

    let rollback = run_bin_with(
        Some(temp.path()),
        &["update", "rollback", "--home", &home, "--json"],
        &[],
    );
    assert_eq!(code(&rollback), 0);
    let value: Value = serde_json::from_str(&stdout(&rollback)).unwrap();
    assert_eq!(value["executed"], false);

    let network_without_manifest = run_bin_with(
        Some(temp.path()),
        &["update", "check", "--network", "--home", &home],
        &[],
    );
    assert_eq!(code(&network_without_manifest), 3);

    let network_on_status = run_bin_with(
        Some(temp.path()),
        &["update", "status", "--network", "--home", &home],
        &[],
    );
    assert_eq!(code(&network_on_status), 2);

    let bad_manifest = run_bin_with(
        Some(temp.path()),
        &[
            "update",
            "check",
            "--network",
            "--manifest-url",
            "http://evil.example/manifest.json",
        ],
        &[],
    );
    assert_eq!(code(&bad_manifest), 2);
}

#[test]
fn serve_cli_prints_status_and_shuts_down_via_control_plane() {
    let temp = TempDir::new("serve-cli");
    let mut child = Command::new(bin())
        .args([
            "serve",
            "--home",
            &temp.path().to_string_lossy(),
            "--port",
            "0",
            "--no-token",
            "--no-helper",
            "--json",
        ])
        .env_remove("GOLDENDIVE_MCP_TOKEN")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn goldendive serve");
    let stdout = child.stdout.take().expect("serve stdout");
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    reader.read_line(&mut line).expect("read serve status line");
    let status: Value = serde_json::from_str(line.trim()).expect("serve status JSON");
    assert_eq!(status["status"], "serving");
    assert_eq!(status["loopback_only"], true);
    assert_eq!(status["mode"], "dry-run");
    assert_eq!(status["planner"], "none");
    assert!(status["helper"]["socket"].is_null());
    let url = status["url"].as_str().expect("serve url").to_string();
    assert!(url.starts_with("http://127.0.0.1:"));

    let shutdown =
        http_client::post_json(&url, "/shutdown", None, &json!({}), Duration::from_secs(2))
            .expect("post /shutdown");
    assert_eq!(shutdown["shutdown"], true);

    let mut remaining = String::new();
    reader
        .read_to_string(&mut remaining)
        .expect("read serve stdout EOF");
    let mut stderr = String::new();
    if let Some(mut handle) = child.stderr.take() {
        let _ = handle.read_to_string(&mut stderr);
    }
    let status = child.wait().expect("wait serve exit");
    assert_eq!(status.code(), Some(0), "stderr: {stderr}");
    assert!(remaining.trim().is_empty());
    assert!(stderr.trim().is_empty(), "serve stderr: {stderr}");
}
