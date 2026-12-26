mod support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gd_cli::http_client;
use gd_cli::serve::{start, ServeOptions};
use gd_mcp::{
    AgentTaskRequest, AgentTaskRuntime, AgentTaskStatus, ControlError, TaskStepRecord, TaskUpdate,
};
use gd_platform::{PlatformKind, StatePaths};
#[cfg(unix)]
use gd_protocol::Mode;
use serde_json::{json, Value};
use support::TempDir;

fn run_cli(args: &[&str]) -> Result<String, gd_cli::CliError> {
    let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    gd_cli::run(&owned)
}

fn write_config(home: &Path) {
    let dir = StatePaths::for_home(home, PlatformKind::current()).config_dir;
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("config.json"),
        r#"{"provider":"demo","providers":[{"name":"demo","base_url":"https://example.test/v1","model":"demo-model","api_key_env":"GD_CLI_HTTP_TEST_KEY"}]}"#,
    )
    .unwrap();
}

#[test]
fn serve_without_helper_returns_503_and_models_reads_control_plane_providers() {
    let temp = TempDir::new("nohelper");
    write_config(temp.path());
    let options = ServeOptions {
        home: Some(temp.path().to_path_buf()),
        port: 0,
        no_token: true,
        helper_disabled: true,
        ..ServeOptions::default()
    };
    let handle = start(options).expect("start serve");
    let info = handle.info().clone();
    assert!(info.addr.ip().is_loopback());
    assert_eq!(info.planner, "none");
    assert!(!info.helper.runtime_wired);
    assert!(info.helper.socket.is_none());
    let url = info.url.clone();

    let health = http_client::get_json(&url, "/health", None, Duration::from_secs(2)).unwrap();
    assert_eq!(health["status"], "ok");
    assert_eq!(health["server"], "goldendive");

    // Loopback-only origin policy is wired through serve: external Origin gets 403.
    let mut stream = TcpStream::connect(info.addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    stream
        .write_all(
            b"GET /health HTTP/1.1\r\nHost: localhost\r\nOrigin: http://evil.example\r\nConnection: close\r\n\r\n",
        )
        .unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    assert!(raw.starts_with("HTTP/1.1 403"), "{raw}");

    // MCP HTTP dispatch works even without a helper runtime; runtime tools report unavailable.
    let init = http_client::post_json(
        &url,
        "/mcp",
        None,
        &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
        Duration::from_secs(2),
    )
    .unwrap();
    assert_eq!(init["result"]["serverInfo"]["name"], "goldendive");
    let status_tool = http_client::post_json(
        &url,
        "/mcp",
        None,
        &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"status","arguments":{}}}),
        Duration::from_secs(2),
    )
    .unwrap();
    assert_eq!(status_tool["result"]["isError"], true);
    assert_eq!(
        status_tool["result"]["structuredContent"]["error"]["code"],
        "capability_unavailable"
    );

    // /providers is populated from config and never includes key material.
    let providers =
        http_client::get_json(&url, "/providers", None, Duration::from_secs(2)).unwrap();
    assert_eq!(providers["count"], 1);
    assert_eq!(providers["providers"][0]["name"], "demo");

    // CLI models --url reads the same control-plane list.
    let models = run_cli(&["models", "--url", &url, "--json"]).unwrap();
    let value: Value = serde_json::from_str(&models).unwrap();
    assert_eq!(value["count"], 1);
    assert_eq!(value["providers"][0]["model"], "demo-model");
    assert!(value["providers"][0].get("api_key").is_none());
    assert!(!models.contains("sk-"));

    // CLI run returns structured 503 (no fake planner/helper).
    let err = run_cli(&[
        "run",
        "click 10 20",
        "--app",
        "Safari",
        "--url",
        &url,
        "--timeout-ms",
        "2000",
    ])
    .unwrap_err();
    assert_eq!(err.exit_code(), 3, "{err}");
    assert_eq!(err.code(), "planner_unavailable");

    // CLI stop is idempotent when idle.
    let stop = run_cli(&["stop", "--url", &url, "--json"]).unwrap();
    let value: Value = serde_json::from_str(&stop).unwrap();
    assert_eq!(value["stopped"], false);
    assert_eq!(value["status"], "idle");

    // /browsers is wired to state_dir/browsers.json (read + App-only POST).
    let browsers = http_client::get_json(&url, "/browsers", None, Duration::from_secs(2)).unwrap();
    assert_eq!(browsers["failClosed"], false);
    assert_eq!(browsers["browsers"].as_array().unwrap().len(), 6);
    let disabled = http_client::post_json(
        &url,
        "/browsers",
        None,
        &json!({"action": "disable", "browser": "safari"}),
        Duration::from_secs(2),
    )
    .unwrap();
    let safari = disabled["browsers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|browser| browser["id"] == "safari")
        .unwrap();
    assert_eq!(safari["enabled"], false);
    assert!(info.to_json()["routes"]["browsers"]
        .as_str()
        .is_some_and(|route| route == "/browsers"));

    // POST /shutdown sets the server's graceful-shutdown flag.
    let shutdown =
        http_client::post_json(&url, "/shutdown", None, &json!({}), Duration::from_secs(2))
            .unwrap();
    assert_eq!(shutdown["shutdown"], true);
    handle.shutdown().unwrap();
}

#[cfg(unix)]
#[test]
fn serve_with_fake_helper_runs_dry_run_and_explicit_background() {
    use support::helper::FakeHelper;

    let temp = TempDir::new("helper");
    write_config(temp.path());
    let fake = FakeHelper::start("serve", Some("s3cret-helper-token"));
    let token = "t".repeat(32);
    let options = ServeOptions {
        home: Some(temp.path().to_path_buf()),
        port: 0,
        token: Some(token.clone()),
        helper_socket: Some(fake.path().to_path_buf()),
        helper_token: Some("s3cret-helper-token".into()),
        mode: Mode::DryRun,
        ..ServeOptions::default()
    };
    let handle = start(options).expect("start dry-run serve");
    let info = handle.info().clone();
    assert_eq!(info.auth, "bearer");
    assert_eq!(info.planner, "line-dsl");
    assert!(info.helper.available, "{:?}", info.helper.reason);
    assert!(info.helper.runtime_wired);
    assert!(!info.to_json().to_string().contains(&token));
    let url = info.url.clone();

    // Unauthorized CLI run/stop/models fail with exit code 5 and no token leak.
    let unauthorized = run_cli(&[
        "run",
        "click 10 20",
        "--app",
        "Safari",
        "--url",
        &url,
        "--json",
    ])
    .unwrap_err();
    assert_eq!(unauthorized.exit_code(), 5, "{unauthorized}");
    assert!(!unauthorized.to_string().contains(&token));

    let dry_run = run_cli(&[
        "run",
        "click 10 20",
        "--app",
        "Safari",
        "--url",
        &url,
        "--token",
        &token,
        "--json",
    ])
    .unwrap();
    assert!(!dry_run.contains(&token));
    let value: Value = serde_json::from_str(&dry_run).unwrap();
    assert_eq!(value["status"], "done");
    assert_eq!(value["task_id"], "task-1");
    assert_eq!(value["steps_total"], 1);
    assert_eq!(value["steps"][0]["tool"], "click");
    assert_eq!(value["steps"][0]["effect"], "unverifiable");
    assert_eq!(value["result"]["effect"], "unverifiable");
    assert_eq!(value["result"]["mode"], "dry-run");
    let ops_before = fake.seen_ops();
    assert!(ops_before.iter().all(|op| op == "health"), "{ops_before:?}");
    assert!(!ops_before.iter().any(|op| op == "click"));

    // Prose needs a model planner; with only the deterministic line planner the
    // control plane returns structured 503 instead of faking execution.
    let prose = run_cli(&[
        "run",
        "please click the button",
        "--app",
        "Safari",
        "--url",
        &url,
        "--token",
        &token,
    ])
    .unwrap_err();
    assert_eq!(prose.exit_code(), 3, "{prose}");
    assert_eq!(prose.code(), "planner_unavailable");

    // MCP tool call over loopback HTTP sees the live helper status.
    let mcp_status = http_client::post_json(
        &url,
        "/mcp",
        Some(&token),
        &json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"status","arguments":{}}}),
        Duration::from_secs(2),
    )
    .unwrap();
    assert_eq!(mcp_status["result"]["isError"], false);
    assert_eq!(
        mcp_status["result"]["structuredContent"]["source"],
        "helper"
    );
    assert_eq!(
        mcp_status["result"]["structuredContent"]["helper"]["pid"],
        4242
    );

    // CLI models reads /providers over authenticated loopback HTTP.
    let models = run_cli(&["models", "--url", &url, "--token", &token, "--json"]).unwrap();
    let value: Value = serde_json::from_str(&models).unwrap();
    assert_eq!(value["count"], 1);
    assert_eq!(value["providers"][0]["name"], "demo");

    handle.shutdown().unwrap();

    // Explicit --mode background dispatches through the real helper executor.
    let options = ServeOptions {
        home: Some(temp.path().to_path_buf()),
        port: 0,
        no_token: true,
        helper_socket: Some(fake.path().to_path_buf()),
        helper_token: Some("s3cret-helper-token".into()),
        mode: Mode::Background,
        ..ServeOptions::default()
    };
    let handle = start(options).expect("start background serve");
    let url = handle.info().url.clone();

    let live = run_cli(&[
        "run",
        "click 10 20",
        "--app",
        "Safari",
        "--url",
        &url,
        "--json",
    ])
    .unwrap();
    let value: Value = serde_json::from_str(&live).unwrap();
    assert_eq!(value["status"], "done", "{value}");
    assert_eq!(value["steps"][0]["tool"], "click");
    assert_eq!(value["steps"][0]["effect"], "confirmed");
    assert_eq!(value["result"]["effect"], "confirmed");
    assert_eq!(value["result"]["mode"], "background");
    let seen = fake.seen();
    let click = seen
        .iter()
        .find(|request| request["op"] == "click")
        .expect("helper click dispatched");
    assert_eq!(click["app"], "Safari");
    assert_eq!(click["x"], 10.0);
    assert_eq!(click["y"], 20.0);
    assert!(seen.iter().any(|request| request["op"] == "reset"));

    // SafetyGate still runs in background mode: a confirmation-required step is
    // refused without an approval hook instead of being dispatched.
    let risky = run_cli(&[
        "run",
        "type \"delete payment\"",
        "--app",
        "Safari",
        "--url",
        &url,
        "--json",
    ])
    .unwrap();
    let value: Value = serde_json::from_str(&risky).unwrap();
    assert_eq!(value["status"], "error", "{value}");
    assert_eq!(value["error"]["code"], "confirmation_required");
    assert_eq!(value["result"]["effect"], "refused");
    assert!(!fake.seen_ops().iter().any(|op| op == "type"));
    handle.shutdown().unwrap();
    fake.stop();
}

#[derive(Clone)]
struct FakeTaskRuntime {
    begins: Arc<AtomicUsize>,
    stops: Arc<AtomicUsize>,
    last_request: Arc<Mutex<Option<AgentTaskRequest>>>,
}

impl FakeTaskRuntime {
    fn new() -> Self {
        Self {
            begins: Arc::new(AtomicUsize::new(0)),
            stops: Arc::new(AtomicUsize::new(0)),
            last_request: Arc::new(Mutex::new(None)),
        }
    }
}

impl AgentTaskRuntime for FakeTaskRuntime {
    fn planner_available(&self) -> bool {
        true
    }

    fn begin(
        &self,
        _task_id: &str,
        request: &AgentTaskRequest,
    ) -> Result<TaskUpdate, ControlError> {
        self.begins.fetch_add(1, Ordering::SeqCst);
        *self.last_request.lock().unwrap() = Some(request.clone());
        let mut update = TaskUpdate::new(AgentTaskStatus::Running);
        update.steps.push(TaskStepRecord {
            tool: "observe".into(),
            app: request.apps.first().cloned(),
            effect: Some("confirmed".into()),
            note: None,
        });
        Ok(update)
    }

    fn approve(
        &self,
        _task_id: &str,
        _approval_id: &str,
        _approved: bool,
    ) -> Result<TaskUpdate, ControlError> {
        Ok(TaskUpdate::new(AgentTaskStatus::Done))
    }

    fn stop(&self, _task_id: &str) -> Result<TaskUpdate, ControlError> {
        self.stops.fetch_add(1, Ordering::SeqCst);
        Ok(TaskUpdate::new(AgentTaskStatus::Stopped))
    }
}

#[test]
fn serve_custom_runtime_conflict_and_stop_flow() {
    let temp = TempDir::new("runtime");
    let runtime = FakeTaskRuntime::new();
    let options = ServeOptions {
        home: Some(temp.path().to_path_buf()),
        port: 0,
        no_token: true,
        helper_disabled: true,
        task_runtime: Some(Arc::new(runtime.clone())),
        ..ServeOptions::default()
    };
    let handle = start(options).expect("start custom runtime serve");
    assert_eq!(handle.info().planner, "custom");
    let url = handle.info().url.clone();

    let first = run_cli(&[
        "run",
        "click 10 20",
        "--app",
        "Safari",
        "--max-turns",
        "5",
        "--max-seconds",
        "30",
        "--approve",
        "none",
        "--approval-seconds",
        "10",
        "--url",
        &url,
        "--json",
    ])
    .unwrap();
    let value: Value = serde_json::from_str(&first).unwrap();
    assert_eq!(value["status"], "running");
    assert_eq!(value["task_id"], "task-1");
    assert_eq!(value["steps_total"], 1);
    assert_eq!(value["steps"][0]["tool"], "observe");
    let seen_request = runtime.last_request.lock().unwrap().clone().unwrap();
    assert_eq!(seen_request.instruction, "click 10 20");
    assert_eq!(seen_request.apps, vec!["Safari".to_string()]);
    assert_eq!(seen_request.max_turns, 5);
    assert_eq!(seen_request.max_seconds, 30);
    assert_eq!(seen_request.approve, gd_mcp::ApproveMode::None);
    assert_eq!(seen_request.approval_seconds, 10);

    let conflict = run_cli(&[
        "run",
        "click 1 1",
        "--app",
        "Safari",
        "--url",
        &url,
        "--json",
    ])
    .unwrap_err();
    assert_eq!(conflict.exit_code(), 4, "{conflict}");
    assert_eq!(conflict.code(), "run_in_progress");

    let mismatch = run_cli(&["stop", "--url", &url, "--task-id", "task-9"]).unwrap_err();
    assert_eq!(mismatch.exit_code(), 4);
    assert_eq!(mismatch.code(), "task_mismatch");

    let stopped = run_cli(&["stop", "--url", &url, "--json"]).unwrap();
    let value: Value = serde_json::from_str(&stopped).unwrap();
    assert_eq!(value["stopped"], true);
    assert_eq!(value["status"], "stopped");
    assert_eq!(value["task_id"], "task-1");
    assert_eq!(runtime.stops.load(Ordering::SeqCst), 1);

    let idle = run_cli(&["stop", "--url", &url, "--json"]).unwrap();
    let value: Value = serde_json::from_str(&idle).unwrap();
    assert_eq!(value["stopped"], false);
    assert_eq!(value["status"], "stopped");

    let second = run_cli(&[
        "run",
        "click 2 2",
        "--app",
        "Safari",
        "--url",
        &url,
        "--json",
    ])
    .unwrap();
    let value: Value = serde_json::from_str(&second).unwrap();
    assert_eq!(value["task_id"], "task-2");
    let stopped_second = run_cli(&["stop", "task-2", "--url", &url, "--json"]).unwrap();
    let value: Value = serde_json::from_str(&stopped_second).unwrap();
    assert_eq!(value["stopped"], true);
    assert_eq!(value["task_id"], "task-2");
    assert_eq!(runtime.stops.load(Ordering::SeqCst), 2);
    handle.shutdown().unwrap();
}

#[test]
fn queue_commands_work_in_process_against_temp_dir() {
    let temp = TempDir::new("queue-inproc");
    let dir = temp.join("desk");
    let dir = dir.to_string_lossy().into_owned();
    let out = run_cli(&[
        "queue", "--kind", "desk", "--dir", &dir, "enqueue", "job one", "--id", "job", "--app",
        "Notes", "--json",
    ])
    .unwrap();
    let value: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["enqueued"]["kind"], "desk");
    assert_eq!(value["enqueued"]["id"], "job");

    let status = run_cli(&["queue", "--kind", "desk", "--dir", &dir, "status", "--json"]).unwrap();
    let value: Value = serde_json::from_str(&status).unwrap();
    assert_eq!(value["counts"]["queued"], 1);
    assert_eq!(value["waiting"][0]["id"], "job");

    let steer = run_cli(&[
        "queue", "--kind", "desk", "--dir", &dir, "steer", "job", "--note", "hurry", "--json",
    ])
    .unwrap();
    let value: Value = serde_json::from_str(&steer).unwrap();
    assert_eq!(value["outcome"], "queued");
    assert_eq!(value["position"], 1);

    let abort = run_cli(&[
        "queue", "--kind", "desk", "--dir", &dir, "abort", "job", "--json",
    ])
    .unwrap();
    let value: Value = serde_json::from_str(&abort).unwrap();
    assert_eq!(value["outcome"], "aborted_queued");
    let list = run_cli(&["queue", "--kind", "desk", "--dir", &dir, "list", "--json"]).unwrap();
    let value: Value = serde_json::from_str(&list).unwrap();
    assert_eq!(value["count"], 0);
}

#[test]
fn serve_provider_write_routes_persist_and_refresh_providers_list() {
    let temp = TempDir::new("providers");
    write_config(temp.path());
    let options = ServeOptions {
        home: Some(temp.path().to_path_buf()),
        port: 0,
        no_token: true,
        helper_disabled: true,
        ..ServeOptions::default()
    };
    let handle = start(options).expect("start serve");
    let info = handle.info().clone();
    let url = info.url.clone();

    let initial = http_client::get_json(&url, "/providers", None, Duration::from_secs(2)).unwrap();
    assert_eq!(initial["count"], 1);
    assert_eq!(initial["selected_provider"], "demo");
    assert_eq!(initial["writable"], true);

    let added = http_client::post_json(
        &url,
        "/providers/set",
        None,
        &json!({
            "name": "second",
            "base_url": "https://second.example.test/v1",
            "model": "m2",
            "api_key_env": "SECOND_KEY"
        }),
        Duration::from_secs(2),
    )
    .unwrap();
    assert_eq!(added["count"], 2);
    assert_eq!(added["selected_provider"], "demo");
    assert!(!added.to_string().contains("SECOND_KEY"));

    let used = http_client::post_json(
        &url,
        "/providers/use",
        None,
        &json!({"name": "second"}),
        Duration::from_secs(2),
    )
    .unwrap();
    assert_eq!(used["selected_provider"], "second");

    let refreshed =
        http_client::get_json(&url, "/providers", None, Duration::from_secs(2)).unwrap();
    assert_eq!(refreshed["count"], 2);
    assert_eq!(refreshed["selected_provider"], "second");

    let config_path = StatePaths::for_home(temp.path(), PlatformKind::current())
        .config_dir
        .join("config.json");
    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(&config_path).unwrap()).unwrap();
    assert_eq!(saved["provider"], "second");
    assert_eq!(saved["providers"].as_array().unwrap().len(), 2);
    assert_eq!(saved["providers"][0]["name"], "demo");
    assert_eq!(saved["providers"][1]["api_key_env"], "SECOND_KEY");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&config_path)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }

    let removed = http_client::post_json(
        &url,
        "/providers/remove",
        None,
        &json!({"name": "demo"}),
        Duration::from_secs(2),
    )
    .unwrap();
    assert_eq!(removed["count"], 1);
    assert_eq!(removed["providers"][0]["name"], "second");

    // /providers/test is wired through the shared service; no env key is set here.
    let missing_key = http_client::post_json(
        &url,
        "/providers/test",
        None,
        &json!({}),
        Duration::from_secs(5),
    )
    .unwrap_err();
    assert_eq!(missing_key.code(), "provider_key_missing");
    assert!(matches!(
        missing_key,
        gd_cli::CliError::Control { status: 503, .. }
    ));
    let missing = http_client::post_json(
        &url,
        "/providers/test",
        None,
        &json!({"provider": "absent"}),
        Duration::from_secs(5),
    )
    .unwrap_err();
    assert_eq!(missing.code(), "provider_not_found");
    assert!(matches!(
        missing,
        gd_cli::CliError::Control { status: 404, .. }
    ));

    handle.shutdown().unwrap();
}

#[test]
fn serve_memory_routes_use_state_dir_sqlite_store() {
    let temp = TempDir::new("memory");
    let state_dir = StatePaths::for_home(temp.path(), PlatformKind::current()).state_dir;
    std::fs::create_dir_all(&state_dir).unwrap();
    let db = state_dir.join(gd_live::memory::MEMORY_DB_FILE);
    {
        let store = gd_live::memory::SqliteMemoryStore::open(&db).unwrap();
        store.put_task("task-1", "one", "done", None).unwrap();
    }
    let options = ServeOptions {
        home: Some(temp.path().to_path_buf()),
        port: 0,
        no_token: true,
        helper_disabled: true,
        ..ServeOptions::default()
    };
    let handle = start(options).expect("start serve");
    let url = handle.info().url.clone();

    let view = http_client::get_json(&url, "/agent/memory", None, Duration::from_secs(2)).unwrap();
    assert_eq!(view["state"], "ok");
    assert_eq!(view["totalRows"], 1);

    let refused = http_client::post_json(
        &url,
        "/agent/memory/clear",
        None,
        &json!({}),
        Duration::from_secs(2),
    )
    .unwrap_err();
    assert_eq!(refused.code(), "confirmation_required");

    let cleared = http_client::post_json(
        &url,
        "/agent/memory/clear",
        None,
        &json!({"confirm": true}),
        Duration::from_secs(2),
    )
    .unwrap();
    assert_eq!(cleared["tasks"], 1);
    assert_eq!(cleared["view"]["totalRows"], 0);
    handle.shutdown().unwrap();
}

#[cfg(unix)]
#[test]
fn serve_voice_routes_use_helper_tts_backend() {
    use support::helper::FakeHelper;

    let temp = TempDir::new("voice-tts");
    let fake = FakeHelper::start("voice-tts", Some("tts-helper-token"));
    let options = ServeOptions {
        home: Some(temp.path().to_path_buf()),
        port: 0,
        no_token: true,
        helper_socket: Some(fake.path().to_path_buf()),
        helper_token: Some("tts-helper-token".into()),
        ..ServeOptions::default()
    };
    let handle = start(options).expect("start serve");
    let url = handle.info().url.clone();

    let voices = http_client::get_json(
        &url,
        "/agent/voice?language=zh-CN&limit=10",
        None,
        Duration::from_secs(2),
    )
    .unwrap();
    assert_eq!(voices["backend"], "helper");
    assert_eq!(voices["count"], 1);
    assert_eq!(voices["voices"][0]["name"], "Tingting");
    assert_eq!(voices["voices"][0]["language"], "zh-CN");
    assert_eq!(voices["limit"], 10);

    let preview = http_client::post_json(
        &url,
        "/agent/voice/preview",
        None,
        &json!({"text": "请帮我打开计算器", "voice": "zh-CN-Tingting"}),
        Duration::from_secs(2),
    )
    .unwrap();
    assert_eq!(preview["ok"], true);
    assert_eq!(preview["audio_end_id"], "audio-end-fake");
    assert_eq!(preview["utterance_id"], "utt-fake");
    assert_eq!(preview["speech_fallback"], true);
    assert_eq!(preview["chars"], 8);
    assert!(!preview.to_string().contains("请帮我打开计算器"));

    let seen = fake.seen();
    assert!(seen.iter().any(|request| request["op"] == "tts.voices"));
    assert!(seen.iter().any(|request| request["op"] == "tts.speak"));
    assert!(seen
        .iter()
        .filter(|request| matches!(request["op"].as_str(), Some("tts.voices" | "tts.speak")))
        .all(|request| request["auth"] == "tts-helper-token"));
    assert!(!preview.to_string().contains("tts-helper-token"));

    handle.shutdown().unwrap();
}

#[test]
fn serve_records_bounded_mcp_client_usage_without_params() {
    let temp = TempDir::new("client-usage");
    write_config(temp.path());
    let options = ServeOptions {
        home: Some(temp.path().to_path_buf()),
        port: 0,
        no_token: true,
        helper_disabled: true,
        ..ServeOptions::default()
    };
    let handle = start(options).expect("start serve");
    let url = handle.info().url.clone();

    let init = http_client::post_json(
        &url,
        "/mcp?client=deepseek-harness",
        None,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {"clientInfo": {"name": "deepseek-harness", "secret": "hidden-param"}}
        }),
        Duration::from_secs(2),
    )
    .unwrap();
    assert!(init["result"]["serverInfo"]["name"].is_string());

    let call = http_client::post_json(
        &url,
        "/mcp?client=deepseek-harness",
        None,
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {"name": "observe", "arguments": {"app": "Safari", "secret": "hidden-argument"}}
        }),
        Duration::from_secs(2),
    )
    .unwrap();
    assert!(call.get("result").is_some() || call.get("error").is_some());

    let log_path = StatePaths::for_home(temp.path(), PlatformKind::current())
        .state_dir
        .join(gd_mcp::CLIENT_USAGE_FILE);
    let text = std::fs::read_to_string(&log_path).expect("usage log written");
    let lines: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["client"], "deepseek-harness");
    assert_eq!(lines[0]["op"], "initialize");
    assert_eq!(lines[0]["ok"], true);
    assert_eq!(lines[1]["client"], "deepseek-harness");
    assert_eq!(lines[1]["op"], "tools/call:observe");
    assert!(lines[1]["ts"].as_u64().unwrap() > 0);
    assert_eq!(lines[0].as_object().unwrap().len(), 4);
    assert!(!text.contains("hidden-param"));
    assert!(!text.contains("hidden-argument"));
    assert!(!text.contains("secret"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&log_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    handle.shutdown().unwrap();
}

#[test]
fn serve_loads_plugins_and_executes_sample_and_excel_actions() {
    let temp = TempDir::new("plugins-serve");
    let config_dir = StatePaths::for_home(temp.path(), PlatformKind::current()).config_dir;
    let plugins_dir = config_dir.join("plugins");
    for plugin in ["sample-minimal", "excel"] {
        let target = plugins_dir.join(plugin);
        std::fs::create_dir_all(&target).unwrap();
        let source = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../plugins")
            .join(plugin)
            .join("manifest.json");
        std::fs::copy(&source, target.join("manifest.json")).unwrap();
    }
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(workspace.join("data")).unwrap();
    std::fs::write(
        workspace.join("data/sample.csv"),
        "name,score\nAda,10\nLin,20\n",
    )
    .unwrap();

    let options = ServeOptions {
        home: Some(temp.path().to_path_buf()),
        port: 0,
        no_token: true,
        helper_disabled: true,
        project_dir: Some(workspace.clone()),
        ..ServeOptions::default()
    };
    let handle = start(options).expect("start serve");
    let url = handle.info().url.clone();
    let init = http_client::post_json(
        &url,
        "/mcp",
        None,
        &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
        Duration::from_secs(2),
    )
    .unwrap();
    assert!(init["result"]["serverInfo"]["name"].is_string());

    let echo = http_client::post_json(
        &url,
        "/mcp",
        None,
        &json!({
            "jsonrpc":"2.0","id":2,"method":"tools/call",
            "params":{"name":"execute_action","arguments":{"action_id":"sample.echo","input":{"text":"hello plugin"}}}
        }),
        Duration::from_secs(2),
    )
    .unwrap();
    assert_eq!(echo["result"]["isError"], false, "{echo}");
    assert_eq!(echo["result"]["structuredContent"]["echo"], "hello plugin");

    let read = http_client::post_json(
        &url,
        "/mcp",
        None,
        &json!({
            "jsonrpc":"2.0","id":3,"method":"tools/call",
            "params":{"name":"execute_action","arguments":{"action_id":"excel.csv.read","input":{"path":"data/sample.csv"}}}
        }),
        Duration::from_secs(2),
    )
    .unwrap();
    assert_eq!(read["result"]["isError"], false, "{read}");
    assert_eq!(read["result"]["structuredContent"]["row_count"], 3);
    assert_eq!(read["result"]["structuredContent"]["rows"][1][0], "Ada");

    let list = http_client::post_json(
        &url,
        "/mcp",
        None,
        &json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"execute_action","arguments":{"action_id":"plugins.list","input":{}}}}),
        Duration::from_secs(2),
    )
    .unwrap();
    assert_eq!(list["result"]["isError"], false, "{list}");
    let actions = list["result"]["structuredContent"]["actions"]
        .as_array()
        .unwrap();
    assert!(actions.iter().any(|action| action["id"] == "sample.echo"));
    assert!(actions
        .iter()
        .any(|action| action["id"] == "excel.csv.read"));
    // Plugins never get to read outside the configured project dir.
    let escape = http_client::post_json(
        &url,
        "/mcp",
        None,
        &json!({
            "jsonrpc":"2.0","id":5,"method":"tools/call",
            "params":{"name":"execute_action","arguments":{"action_id":"excel.csv.read","input":{"path":"../outside.csv"}}}
        }),
        Duration::from_secs(2),
    )
    .unwrap();
    assert_eq!(escape["result"]["isError"], true, "{escape}");
    handle.shutdown().unwrap();
}
