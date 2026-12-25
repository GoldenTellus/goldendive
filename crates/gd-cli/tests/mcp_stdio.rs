mod support;

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::{json, Value};
use support::TempDir;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_goldendive")
}

fn run_mcp(
    home: &std::path::Path,
    args: &[&str],
    envs: &[(&str, &str)],
    input: &str,
) -> (i32, Vec<Value>, String) {
    let mut cmd = Command::new(bin());
    cmd.arg("mcp")
        .args(args)
        .env("HOME", home)
        .env_remove("GOLDENDIVE_MCP_TOKEN")
        .env_remove("GOLDENDIVE_HELPER_TOKEN")
        .env_remove("GOLDENDIVE_HELPER_SOCKET")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if cfg!(windows) {
        cmd.env("USERPROFILE", home);
    }
    for (key, value) in envs {
        cmd.env(key, value);
    }
    let mut child = cmd.spawn().expect("spawn goldendive mcp");
    {
        let mut stdin = child.stdin.take().expect("stdin");
        stdin.write_all(input.as_bytes()).expect("write mcp input");
    }
    let output = child.wait_with_output().expect("wait mcp");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let lines: Vec<Value> = stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            serde_json::from_str(line).unwrap_or_else(|e| panic!("bad JSONL line {line:?}: {e}"))
        })
        .collect();
    (output.status.code().unwrap_or(-1), lines, stderr)
}

fn jsonl(requests: &[Value]) -> String {
    let mut out = String::new();
    for request in requests {
        out.push_str(&request.to_string());
        out.push('\n');
    }
    out
}

#[test]
fn mcp_no_helper_returns_structured_errors_and_clean_eof() {
    let temp = TempDir::new("mcp-nohelper");
    let input = jsonl(&[
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"status","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"observe","arguments":{"app":"Safari"}}}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"list_apps","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"run_task","arguments":{"text":"click 1 2"}}}),
        json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"execute_action","arguments":{"action_id":"browser.list_tabs","input":{"browser":"chrome","endpoint":"127.0.0.1:9222"}}}}),
    ]);
    let (code, lines, _stderr) = run_mcp(
        temp.path(),
        &["--no-helper", "--mode", "dry-run"],
        &[],
        &input,
    );
    assert_eq!(code, 0);
    assert_eq!(lines.len(), 7);
    assert_eq!(lines[0]["id"], 1);
    assert_eq!(lines[0]["result"]["serverInfo"]["name"], "goldendive");
    assert_eq!(lines[1]["id"], 2);
    assert_eq!(lines[1]["result"]["tools"].as_array().unwrap().len(), 16);
    for index in [2usize, 3, 5] {
        assert_eq!(lines[index]["result"]["isError"], true, "{index}");
        assert_eq!(
            lines[index]["result"]["structuredContent"]["error"]["code"], "capability_unavailable",
            "{index}"
        );
    }
    assert_eq!(lines[4]["id"], 5);
    assert_eq!(lines[4]["result"]["isError"], false);
    // Browser actions are wired in stdio; without the MCP grant they fall back.
    assert_eq!(lines[6]["id"], 7);
    assert_eq!(lines[6]["result"]["isError"], false);
    assert_eq!(lines[6]["result"]["structuredContent"]["route"], "native");
    assert_eq!(
        lines[6]["result"]["structuredContent"]["fallback"]["code"],
        "mcp_browser_off"
    );
}

#[cfg(unix)]
#[test]
fn mcp_stdio_bridges_fake_helper_socket_and_reports_live_results() {
    use support::helper::FakeHelper;

    let temp = TempDir::new("mcp-helper");
    let fake = FakeHelper::start("mcp", Some("s3cret-helper-token"));
    let socket = fake.path().to_string_lossy().into_owned();
    let input = jsonl(&[
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"status","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"observe","arguments":{"app":"Safari"}}}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"act","arguments":{"app":"Safari","steps":[{"click":[10,20]}]}}}),
        json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"run_task","arguments":{"text":"click 1 2"}}}),
        json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"execute_action","arguments":{"action_id":"browser.list_tabs","input":{"browser":"chrome","endpoint":"127.0.0.1:9222"}}}}),
    ]);
    let (code, lines, stderr) = run_mcp(
        temp.path(),
        &["--helper-socket", &socket, "--mode", "background"],
        &[("GOLDENDIVE_HELPER_TOKEN", "s3cret-helper-token")],
        &input,
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert_eq!(lines.len(), 7, "stderr: {stderr}");
    assert_eq!(lines[0]["result"]["serverInfo"]["name"], "goldendive");
    assert_eq!(lines[1]["result"]["tools"].as_array().unwrap().len(), 16);

    let status = &lines[2]["result"];
    assert_eq!(status["isError"], false, "{status}");
    assert_eq!(status["structuredContent"]["source"], "helper");
    assert_eq!(status["structuredContent"]["readiness"], "healthy");
    assert_eq!(status["structuredContent"]["helper"]["pid"], 4242);

    let observe = &lines[3]["result"];
    assert_eq!(observe["isError"], false, "{observe}");
    assert_eq!(observe["structuredContent"]["text"], "0 window Safari");

    let act = &lines[4]["result"];
    assert_eq!(act["isError"], false, "{act}");
    assert_eq!(act["structuredContent"]["effect"], "confirmed");
    assert_eq!(act["structuredContent"]["steps_run"], 1);

    let run_task = &lines[5]["result"];
    assert_eq!(run_task["isError"], true);
    assert_eq!(
        run_task["structuredContent"]["error"]["code"],
        "capability_unavailable"
    );

    let ops = fake.seen_ops();
    for expected in ["health", "ax", "click", "reset"] {
        assert!(
            ops.iter().any(|op| op == expected),
            "missing {expected} in {ops:?}"
        );
    }
    let seen = fake.seen();
    let click = seen
        .iter()
        .find(|request| request["op"] == "click")
        .unwrap();
    assert_eq!(click["app"], "Safari");
    assert_eq!(click["x"], 10.0);
    assert_eq!(click["y"], 20.0);
    assert!(seen
        .iter()
        .all(|request| request["auth"] == "s3cret-helper-token"));
    fake.stop();
}

#[cfg(unix)]
#[test]
fn mcp_stdio_with_missing_helper_socket_is_clean_and_honest() {
    let temp = TempDir::new("mcp-missing");
    let missing =
        std::env::temp_dir().join(format!("gd-cli-missing-helper-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&missing);
    let input = jsonl(&[
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"status","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"observe","arguments":{"app":"Safari"}}}),
    ]);
    let (code, lines, stderr) = run_mcp(
        temp.path(),
        &[
            "--helper-socket",
            &missing.to_string_lossy(),
            "--mode",
            "background",
        ],
        &[],
        &input,
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert_eq!(lines.len(), 3, "stderr: {stderr}");
    for index in [1usize, 2] {
        assert_eq!(lines[index]["result"]["isError"], true, "{index}");
        assert_eq!(
            lines[index]["result"]["structuredContent"]["error"]["code"], "capability_unavailable",
            "{index}"
        );
    }
    assert!(!lines[1]["result"]["content"].as_array().unwrap().is_empty());
}

#[cfg(unix)]
#[test]
fn mcp_stdio_wrong_helper_token_reports_auth_failure() {
    use support::helper::FakeHelper;

    let temp = TempDir::new("mcp-auth");
    let fake = FakeHelper::start("mcp-auth", Some("expected-token"));
    let socket = fake.path().to_string_lossy().into_owned();
    let input = jsonl(&[
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"status","arguments":{}}}),
    ]);
    let (code, lines, stderr) = run_mcp(
        temp.path(),
        &["--helper-socket", &socket, "--mode", "dry-run"],
        &[("GOLDENDIVE_HELPER_TOKEN", "wrong-token")],
        &input,
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["result"]["isError"], true);
    assert_eq!(
        lines[0]["result"]["structuredContent"]["error"]["code"],
        "helper_auth_failed"
    );
    assert!(!lines[0].to_string().contains("wrong-token"));
    assert!(!lines[0].to_string().contains("expected-token"));
    fake.stop();
}
