#![cfg(unix)]

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gd_mcp::channel::backend::{BackendCall, BackendError, ChannelBackend};
use gd_mcp::channel::{StdioBackendConfig, StdioJsonlBackend};
use serde_json::{json, Value};

static NEXT: AtomicU64 = AtomicU64::new(0);

fn temp_path(name: &str) -> PathBuf {
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!(
        "gd-channel-stdio-{}-{id}-{name}",
        std::process::id()
    ))
}

fn call(tool: &str, timeout: Duration) -> BackendCall {
    BackendCall {
        call_id: "call-1".into(),
        channel_id: "ch-1".into(),
        tool: tool.into(),
        arguments: json!({"app": "Calculator", "note": "secret-value"}),
        run_id: Some("run-1".into()),
        timeout,
    }
}

fn shell_backend(
    script: &str,
    extra_args: Vec<String>,
    config: StdioBackendConfig,
) -> StdioJsonlBackend {
    let mut args = vec!["-c".to_string(), script.to_string(), "sh".to_string()];
    args.extend(extra_args);
    let mut config = config;
    config.program = "/bin/sh".into();
    config.args = args;
    StdioJsonlBackend::new(config).expect("valid stdio config")
}

#[test]
fn stdio_backend_frames_request_and_response() {
    let path = temp_path("request.jsonl");
    let script = "IFS= read -r line; printf '%s\\n' \"$line\" > \"$1\"; printf '%s\\n' '{\"id\":\"call-1\",\"ok\":true,\"result\":{\"summary\":\"pong\"}}'";
    let backend = shell_backend(
        script,
        vec![path.to_string_lossy().into_owned()],
        StdioBackendConfig::new("/bin/sh", Vec::new()).with_timeout(Duration::from_secs(3)),
    );
    let result = backend
        .invoke(&call("observe", Duration::from_secs(2)))
        .unwrap();
    assert_eq!(result["summary"], "pong");
    let written = fs::read_to_string(&path).unwrap_or_default();
    let _ = fs::remove_file(&path);
    let request: Value = serde_json::from_str(written.trim()).expect("request jsonl");
    assert_eq!(request["protocol"], gd_mcp::channel::CHANNEL_PROTOCOL);
    assert_eq!(request["id"], "call-1");
    assert_eq!(request["channel_id"], "ch-1");
    assert_eq!(request["tool"], "observe");
    assert_eq!(request["arguments"]["app"], "Calculator");
    assert_eq!(request["run_id"], "run-1");
    assert_eq!(request["timeout_ms"], 2000);
}

#[test]
fn stdio_backend_reports_structured_errors_and_malformed_output() {
    let error_script = "IFS= read -r line; printf '%s\\n' '{\"id\":\"call-1\",\"ok\":false,\"error\":{\"message\":\"nope\"}}'";
    let backend = shell_backend(
        error_script,
        vec![],
        StdioBackendConfig::new("/bin/sh", Vec::new()),
    );
    match backend
        .invoke(&call("observe", Duration::from_secs(2)))
        .unwrap_err()
    {
        BackendError::Rejected { code, message } => {
            assert_eq!(code, "channel_tool_error");
            assert_eq!(message, "nope");
        }
        other => panic!("unexpected {other:?}"),
    }

    let malformed = shell_backend(
        "IFS= read -r line; printf 'not json\\n'",
        vec![],
        StdioBackendConfig::new("/bin/sh", Vec::new()),
    );
    assert!(matches!(
        malformed.invoke(&call("observe", Duration::from_secs(2))).unwrap_err(),
        BackendError::Failed(message) if message.contains("malformed JSON")
    ));

    let mismatch = shell_backend(
        "IFS= read -r line; printf '%s\\n' '{\"id\":\"other\",\"ok\":true,\"result\":{}}'",
        vec![],
        StdioBackendConfig::new("/bin/sh", Vec::new()),
    );
    assert!(matches!(
        mismatch.invoke(&call("observe", Duration::from_secs(2))).unwrap_err(),
        BackendError::Failed(message) if message.contains("id mismatch")
    ));

    let empty = shell_backend(
        "IFS= read -r line; :",
        vec![],
        StdioBackendConfig::new("/bin/sh", Vec::new()),
    );
    assert!(matches!(
        empty
            .invoke(&call("observe", Duration::from_secs(2)))
            .unwrap_err(),
        BackendError::Failed(_)
    ));
}

#[test]
fn stdio_backend_bounds_output() {
    let big = format!(
        "IFS= read -r line; printf '%s\\n' '{{\"id\":\"call-1\",\"ok\":true,\"result\":{{\"blob\":\"{}\"}}}}'",
        "x".repeat(200)
    );
    let backend = shell_backend(
        &big,
        vec![],
        StdioBackendConfig::new("/bin/sh", Vec::new()).with_limits(64, 64),
    );
    assert!(matches!(
        backend.invoke(&call("observe", Duration::from_secs(2))).unwrap_err(),
        BackendError::Failed(message) if message.contains("size limit")
    ));
}

#[test]
fn stdio_backend_times_out_and_kills_child() {
    let pid_path = temp_path("pid");
    let script = "echo $$ > \"$1\"; exec sleep 5";
    let backend = shell_backend(
        script,
        vec![pid_path.to_string_lossy().into_owned()],
        StdioBackendConfig::new("/bin/sh", Vec::new()).with_timeout(Duration::from_millis(150)),
    );
    let started = Instant::now();
    let err = backend
        .invoke(&call("observe", Duration::from_secs(5)))
        .unwrap_err();
    assert_eq!(err, BackendError::Timeout);
    assert!(started.elapsed() < Duration::from_secs(2));
    let pid = fs::read_to_string(&pid_path).expect("pid file");
    let _ = fs::remove_file(&pid_path);
    let pid = pid.trim().to_string();
    let mut gone = false;
    for _ in 0..50 {
        let status = Command::new("kill")
            .arg("-0")
            .arg(&pid)
            .stderr(std::process::Stdio::null())
            .status();
        if !status.map(|s| s.success()).unwrap_or(false) {
            gone = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(gone, "timed-out child {pid} should be killed");
}

#[test]
fn stdio_backend_spawn_failure_and_config_validation() {
    let backend = StdioJsonlBackend::new(StdioBackendConfig::new(
        "/definitely/not/a/real/goldendive-channel-backend",
        Vec::new(),
    ))
    .unwrap();
    assert!(matches!(
        backend
            .invoke(&call("observe", Duration::from_millis(500)))
            .unwrap_err(),
        BackendError::Unavailable(_)
    ));
    for bad in [
        StdioBackendConfig::new("", Vec::new()),
        StdioBackendConfig::new("/bin/sh", vec!["a\0b".into()]),
        StdioBackendConfig::new("/bin/sh", vec!["x".into(); 40]),
        StdioBackendConfig::new("/bin/sh", Vec::new()).with_timeout(Duration::ZERO),
        StdioBackendConfig::new("/bin/sh", Vec::new()).with_limits(0, 64),
        StdioBackendConfig::new("/bin/sh", Vec::new()).with_limits(128, 64),
    ] {
        assert!(matches!(StdioJsonlBackend::new(bad), Err(err) if err.code == "invalid_args"));
    }
}
