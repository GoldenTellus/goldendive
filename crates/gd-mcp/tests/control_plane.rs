#[path = "support/mod.rs"]
mod support;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use gd_config::{Config, ProviderConfig};
use gd_discovery::default_catalog;
use gd_mcp::control_plane::{
    handle_control_request, is_task_tool_allowed, parse_approve_request, parse_stop_request,
    parse_task_request, AgentTaskRequest, AgentTaskRuntime, AgentTaskStatus, ApproveMode,
    ControlError, ControlPlane, PendingApproval, TaskStepRecord, TaskUpdate, TASK_ALLOWED_TOOLS,
};
use gd_mcp::http::MAX_HTTP_BODY_BYTES;
use gd_mcp::{HttpPolicy, McpHttpServer, McpServer, ToolError, ToolHandler, ToolResult};
use serde_json::{json, Value};
use support::*;

struct FakeRuntime {
    planner: bool,
    begins: Mutex<VecDeque<Result<TaskUpdate, ControlError>>>,
    approves: Mutex<VecDeque<Result<TaskUpdate, ControlError>>>,
    begin_requests: Mutex<Vec<AgentTaskRequest>>,
    approve_calls: Mutex<Vec<(String, String, bool)>>,
}

impl FakeRuntime {
    fn new(
        planner: bool,
        begins: Vec<Result<TaskUpdate, ControlError>>,
        approves: Vec<Result<TaskUpdate, ControlError>>,
    ) -> Self {
        Self {
            planner,
            begins: Mutex::new(begins.into()),
            approves: Mutex::new(approves.into()),
            begin_requests: Mutex::new(Vec::new()),
            approve_calls: Mutex::new(Vec::new()),
        }
    }
}

impl AgentTaskRuntime for FakeRuntime {
    fn planner_available(&self) -> bool {
        self.planner
    }

    fn begin(
        &self,
        _task_id: &str,
        request: &AgentTaskRequest,
    ) -> Result<TaskUpdate, ControlError> {
        self.begin_requests.lock().unwrap().push(request.clone());
        self.begins
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| Err(ControlError::internal("no scripted begin")))
    }

    fn approve(
        &self,
        task_id: &str,
        approval_id: &str,
        approved: bool,
    ) -> Result<TaskUpdate, ControlError> {
        self.approve_calls.lock().unwrap().push((
            task_id.to_string(),
            approval_id.to_string(),
            approved,
        ));
        self.approves
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| Err(ControlError::internal("no scripted approve")))
    }
}

fn step(tool: &str) -> TaskStepRecord {
    TaskStepRecord {
        tool: tool.into(),
        app: Some("Safari".into()),
        effect: Some("confirmed".into()),
        note: None,
    }
}

fn done_update(tools: &[&str]) -> TaskUpdate {
    let mut update = TaskUpdate::new(AgentTaskStatus::Done);
    update.steps = tools.iter().map(|tool| step(tool)).collect();
    update.result = Some(json!({"ok": true}));
    update
}

fn running_update() -> TaskUpdate {
    TaskUpdate::new(AgentTaskStatus::Running)
}

fn pending_update() -> TaskUpdate {
    let mut update = TaskUpdate::new(AgentTaskStatus::Running);
    update.steps.push(step("observe"));
    update.pending = Some(PendingApproval {
        approval_id: "appr-1".into(),
        name: "click".into(),
        args: json!({"x": 1, "y": 2}),
        app: "Safari".into(),
        target: json!({"kind": "point", "x": 1, "y": 2}),
        secure_field: false,
    });
    update
}

fn json_headers() -> Vec<(String, String)> {
    vec![("Content-Type".into(), "application/json".into())]
}

fn send(plane: &ControlPlane, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
    let body = body
        .map(|value| value.to_string().into_bytes())
        .unwrap_or_default();
    let response = handle_control_request(plane, method, path, &json_headers(), &body);
    let value = if response.body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&response.body).unwrap_or(Value::Null)
    };
    (response.status, value)
}

fn valid_body() -> Value {
    json!({"instruction": "click it", "apps": ["Safari"]})
}

#[test]
fn task_request_validation_ranges_and_defaults() {
    let spec = parse_task_request(&valid_body()).unwrap();
    assert_eq!(spec.instruction, "click it");
    assert_eq!(spec.apps, vec!["Safari"]);
    assert_eq!(spec.max_turns, 20);
    assert_eq!(spec.max_seconds, 300);
    assert_eq!(spec.approve, ApproveMode::Acts);
    assert_eq!(spec.approval_seconds, 300);

    for alias in ["text", "task", "prompt"] {
        let spec = parse_task_request(&json!({alias: "hello", "apps": ["Notes"]})).unwrap();
        assert_eq!(spec.instruction, "hello", "{alias}");
    }
    let eight = ["A", "B", "C", "D", "E", "F", "G", "H"];
    let spec = parse_task_request(&json!({"instruction": "x", "apps": eight})).unwrap();
    assert_eq!(spec.apps.len(), 8);
    let spec = parse_task_request(&json!({
        "instruction": "x",
        "apps": ["Safari"],
        "max_turns": 40,
        "max_seconds": 900,
        "approve": "none",
        "approval_seconds": 900,
    }))
    .unwrap();
    assert_eq!(spec.max_turns, 40);
    assert_eq!(spec.max_seconds, 900);
    assert_eq!(spec.approve, ApproveMode::None);
    assert_eq!(spec.approval_seconds, 900);
    let min = parse_task_request(&json!({
        "instruction": "x",
        "apps": ["Safari"],
        "max_turns": 1,
        "max_seconds": 10,
        "approval_seconds": 5,
    }))
    .unwrap();
    assert_eq!(
        (min.max_turns, min.max_seconds, min.approval_seconds),
        (1, 10, 5)
    );

    let invalid = [
        json!({"apps": ["Safari"]}),
        json!({"instruction": "", "apps": ["Safari"]}),
        json!({"instruction": "x"}),
        json!({"instruction": "x", "apps": []}),
        json!({"instruction": "x", "apps": ["1", "2", "3", "4", "5", "6", "7", "8", "9"]}),
        json!({"instruction": "x", "apps": ["Safari", "safari"]}),
        json!({"instruction": "x", "apps": [""]}),
        json!({"instruction": "x", "apps": ["Safari"], "max_turns": 0}),
        json!({"instruction": "x", "apps": ["Safari"], "max_turns": 41}),
        json!({"instruction": "x", "apps": ["Safari"], "max_turns": 1.5}),
        json!({"instruction": "x", "apps": ["Safari"], "max_seconds": 9}),
        json!({"instruction": "x", "apps": ["Safari"], "max_seconds": 901}),
        json!({"instruction": "x", "apps": ["Safari"], "approve": "all"}),
        json!({"instruction": "x", "apps": ["Safari"], "approve": true}),
        json!({"instruction": "x", "apps": ["Safari"], "approval_seconds": 4}),
        json!({"instruction": "x", "apps": ["Safari"], "approval_seconds": 901}),
        json!({"instruction": "x", "apps": ["Safari"], "unknown": 1}),
        json!({"instruction": "x", "text": "y", "apps": ["Safari"]}),
        json!(["not", "object"]),
    ];
    for body in &invalid {
        let error = parse_task_request(body).unwrap_err();
        assert_eq!(error.status, 400, "{body}");
        assert_eq!(error.code, "invalid_args", "{body}");
    }

    let approve = parse_approve_request(&json!({"approval_id": "a1", "approved": true})).unwrap();
    assert_eq!(approve.approval_id, "a1");
    assert!(approve.approved);
    assert_eq!(approve.approval_seconds, None);
    let approve = parse_approve_request(&json!({
        "approval_id": "a1",
        "approved": false,
        "approval_seconds": 5,
    }))
    .unwrap();
    assert!(!approve.approved);
    assert_eq!(approve.approval_seconds, Some(5));
    for body in [
        json!({"approved": true}),
        json!({"approval_id": "", "approved": true}),
        json!({"approval_id": "a1"}),
        json!({"approval_id": "a1", "approved": "yes"}),
        json!({"approval_id": "a1", "approved": true, "approval_seconds": 4}),
        json!({"approval_id": "a1", "approved": true, "approval_seconds": 901}),
        json!({"approval_id": "a1", "approved": true, "extra": 1}),
        json!([1, 2]),
    ] {
        let error = parse_approve_request(&body).unwrap_err();
        assert_eq!(error.status, 400, "{body}");
    }
}

#[test]
fn task_503_without_planner_or_runtime() {
    let unconfigured = ControlPlane::default();
    let (status, body) = send(&unconfigured, "POST", "/agent/task", Some(valid_body()));
    assert_eq!(status, 503);
    assert_eq!(body["error"]["code"], "planner_unavailable");

    let runtime = Arc::new(FakeRuntime::new(false, vec![], vec![]));
    let plane = ControlPlane::new(runtime);
    let (status, body) = send(&plane, "POST", "/agent/task", Some(valid_body()));
    assert_eq!(status, 503);
    assert_eq!(body["error"]["code"], "planner_unavailable");
    assert_eq!(plane.status_json_for_test()["status"], "idle");
}

#[test]
fn task_409_conflict_does_not_interrupt_active_run() {
    let runtime = Arc::new(FakeRuntime::new(true, vec![Ok(running_update())], vec![]));
    let plane = ControlPlane::new(runtime.clone());
    let (status, body) = send(&plane, "POST", "/agent/task", Some(valid_body()));
    assert_eq!(status, 200);
    assert_eq!(body["status"], "running");
    assert_eq!(body["task_id"], "task-1");

    let (status, body) = send(&plane, "POST", "/agent/task", Some(valid_body()));
    assert_eq!(status, 409);
    assert_eq!(body["error"]["code"], "run_in_progress");
    assert_eq!(runtime.begin_requests.lock().unwrap().len(), 1);

    let (status, body) = send(&plane, "GET", "/agent/task", None);
    assert_eq!(status, 200);
    assert_eq!(body["status"], "running");
    assert_eq!(body["task_id"], "task-1");
}

#[test]
fn task_approval_flow_pending_fields_and_resume() {
    let runtime = Arc::new(FakeRuntime::new(
        true,
        vec![Ok(pending_update())],
        vec![Ok(done_update(&["click"]))],
    ));
    let plane = ControlPlane::new(runtime.clone());
    let (status, body) = send(&plane, "POST", "/agent/task", Some(valid_body()));
    assert_eq!(status, 200);
    assert_eq!(body["status"], "running");
    assert_eq!(body["pending"]["approval_id"], "appr-1");
    assert_eq!(body["pending"]["name"], "click");
    assert_eq!(body["pending"]["args"]["x"], 1);
    assert_eq!(body["pending"]["app"], "Safari");
    assert_eq!(body["pending"]["target"]["kind"], "point");
    assert_eq!(body["pending"]["secure_field"], false);
    assert_eq!(body["steps"].as_array().unwrap().len(), 1);

    let (status, body) = send(
        &plane,
        "POST",
        "/agent/task/approve",
        Some(json!({"approval_id": "wrong", "approved": true})),
    );
    assert_eq!(status, 409);
    assert_eq!(body["error"]["code"], "approval_mismatch");
    assert!(runtime.approve_calls.lock().unwrap().is_empty());

    let (status, body) = send(
        &plane,
        "POST",
        "/agent/task/approve",
        Some(json!({"approval_id": "appr-1", "approved": true})),
    );
    assert_eq!(status, 200);
    assert_eq!(body["status"], "done");
    assert!(body["pending"].is_null());
    assert_eq!(body["steps"].as_array().unwrap().len(), 2);
    assert_eq!(body["steps_total"], 2);
    assert_eq!(body["result"]["ok"], true);
    let calls = runtime.approve_calls.lock().unwrap().clone();
    assert_eq!(
        calls,
        vec![("task-1".to_string(), "appr-1".to_string(), true)]
    );

    let (status, body) = send(&plane, "GET", "/agent/task", None);
    assert_eq!(status, 200);
    assert_eq!(body["status"], "done");

    let (status, body) = send(
        &plane,
        "POST",
        "/agent/task/approve",
        Some(json!({"approval_id": "appr-1", "approved": true})),
    );
    assert_eq!(status, 409);
    assert_eq!(body["error"]["code"], "no_active_task");
}

#[test]
fn task_approve_requires_pending_approval_and_denial_stops() {
    let runtime = Arc::new(FakeRuntime::new(true, vec![Ok(running_update())], vec![]));
    let plane = ControlPlane::new(runtime);
    let (status, _) = send(&plane, "POST", "/agent/task", Some(valid_body()));
    assert_eq!(status, 200);
    let (status, body) = send(
        &plane,
        "POST",
        "/agent/task/approve",
        Some(json!({"approval_id": "appr-1", "approved": true})),
    );
    assert_eq!(status, 409);
    assert_eq!(body["error"]["code"], "no_pending_approval");

    let mut stopped = TaskUpdate::new(AgentTaskStatus::Stopped);
    stopped.error = Some(json!({"code": "denied"}));
    let runtime = Arc::new(FakeRuntime::new(
        true,
        vec![Ok(pending_update())],
        vec![Ok(stopped)],
    ));
    let plane = ControlPlane::new(runtime);
    let (status, _) = send(&plane, "POST", "/agent/task", Some(valid_body()));
    assert_eq!(status, 200);
    let (status, body) = send(
        &plane,
        "POST",
        "/agent/task/approve",
        Some(json!({"approval_id": "appr-1", "approved": false})),
    );
    assert_eq!(status, 200);
    assert_eq!(body["status"], "stopped");
    assert!(body["pending"].is_null());
    assert_eq!(body["error"]["code"], "denied");
}

#[test]
fn task_retention_is_thirty_steps_and_tool_allowlist_is_enforced() {
    let tools: Vec<&str> = (0..35).map(|_| "observe").collect();
    let runtime = Arc::new(FakeRuntime::new(
        true,
        vec![Ok(done_update(&tools))],
        vec![],
    ));
    let plane = ControlPlane::new(runtime);
    let (status, body) = send(&plane, "POST", "/agent/task", Some(valid_body()));
    assert_eq!(status, 200);
    let steps = body["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 30);
    assert_eq!(steps[0]["step"], 6);
    assert_eq!(steps[29]["step"], 35);
    assert_eq!(body["steps_total"], 35);
    for key in body.as_object().unwrap().keys() {
        assert!(!key.contains("memory") && !key.contains("thread"), "{key}");
    }

    for tool in [
        "observe",
        "click",
        "type_text",
        "press_key",
        "scroll",
        "wait_for",
        "open_app",
    ] {
        assert!(is_task_tool_allowed(tool), "{tool}");
        assert!(TASK_ALLOWED_TOOLS.contains(&tool));
    }
    for tool in ["quit", "front", "draw", "settings", "click_anything"] {
        assert!(!is_task_tool_allowed(tool), "{tool}");
        let mut update = TaskUpdate::new(AgentTaskStatus::Done);
        update.steps.push(step("observe"));
        update.steps.push(step(tool));
        let runtime = Arc::new(FakeRuntime::new(true, vec![Ok(update)], vec![]));
        let plane = ControlPlane::new(runtime);
        let (status, body) = send(&plane, "POST", "/agent/task", Some(valid_body()));
        assert_eq!(status, 200);
        assert_eq!(body["status"], "error", "{tool}");
        assert_eq!(body["error"]["code"], "tool_not_allowed", "{tool}");
        assert!(body["steps"].as_array().unwrap().is_empty(), "{tool}");
    }
}

#[test]
fn providers_and_guides_are_read_only_lists() {
    let config = Config {
        providers: vec![ProviderConfig {
            name: "local".into(),
            base_url: "http://127.0.0.1:11434/v1".into(),
            model: "m".into(),
            api_key_env: Some("SECRET_ENV_NAME".into()),
            convention: "openai".into(),
            stream: true,
            live: false,
        }],
        ..Config::default()
    };
    let plane = ControlPlane::default()
        .with_config(&config)
        .with_catalog(&default_catalog());
    let (status, body) = send(&plane, "GET", "/providers", None);
    assert_eq!(status, 200);
    assert_eq!(body["count"], 1);
    assert_eq!(body["providers"][0]["name"], "local");
    assert_eq!(
        body["providers"][0]["base_url"],
        "http://127.0.0.1:11434/v1"
    );
    assert_eq!(body["providers"][0]["api_key_configured"], true);
    assert!(!body.to_string().contains("SECRET_ENV_NAME"));

    let (status, body) = send(&plane, "GET", "/guides", None);
    assert_eq!(status, 200);
    assert_eq!(body["catalog_version"], 2);
    assert!(body["count"].as_u64().unwrap() > 10);
    let appearance = body["guides"]
        .as_array()
        .unwrap()
        .iter()
        .find(|guide| guide["id"] == "core.appearance")
        .unwrap();
    assert!(appearance["guide"].as_str().unwrap().contains("dark"));
    assert_eq!(appearance["mutating"], true);

    for path in ["/providers", "/guides"] {
        let response = handle_control_request(&plane, "POST", path, &json_headers(), b"{}");
        assert_eq!(response.status, 405, "{path}");
        assert_eq!(response.header("allow"), Some("GET"));
    }
    let response = handle_control_request(&plane, "GET", "/providers/set", &json_headers(), b"{}");
    assert_eq!(response.status, 405);
    assert_eq!(response.header("allow"), Some("POST"));
}

#[test]
fn control_plane_error_methods_and_unsupported_routes() {
    let plane = ControlPlane::default();
    for (method, path) in [
        ("GET", "/agent"),
        ("GET", "/agent/task/unknown"),
        ("POST", "/point/move"),
        ("POST", "/voice/stream?fallback=1"),
        ("GET", "/browsers/extra"),
        ("GET", "/guides/extra"),
    ] {
        let (status, body) = send(&plane, method, path, None);
        assert_eq!(status, 501, "{method} {path}");
        assert_eq!(body["error"]["code"], "not_implemented", "{method} {path}");
    }
    let (_, body) = send(&plane, "POST", "/voice/stream?fallback=1", None);
    assert_eq!(body["error"]["route"], "/voice/stream");

    // GET /channel/attach without an SSE Accept header asks for event-stream;
    // the channel routes themselves are covered by tests/channel_http.rs.
    let (status, body) = send(&plane, "GET", "/channel/attach", None);
    assert_eq!(status, 406);
    assert_eq!(body["error"]["code"], "sse_required");

    // /shutdown requires a wired server flag; without one it reports 503 honestly.
    let (status, body) = send(&plane, "POST", "/shutdown", None);
    assert_eq!(status, 503);
    assert_eq!(body["error"]["code"], "shutdown_unavailable");
    let (status, _) = send(&plane, "GET", "/shutdown", None);
    assert_eq!(status, 405);
    let flag = Arc::new(AtomicBool::new(false));
    let plane = ControlPlane::default().with_shutdown_flag(flag.clone());
    let (status, body) = send(&plane, "POST", "/shutdown", None);
    assert_eq!(status, 200);
    assert_eq!(body["shutdown"], true);
    assert!(flag.load(Ordering::Relaxed));

    for (method, path, allow) in [
        ("PUT", "/agent/task", "GET, POST"),
        ("GET", "/agent/task/approve", "POST"),
        ("POST", "/providers", "GET"),
        ("GET", "/providers/set", "POST"),
        ("GET", "/providers/use", "POST"),
        ("GET", "/providers/remove", "POST"),
        ("GET", "/providers/test", "POST"),
        ("DELETE", "/guides", "GET"),
        ("PUT", "/browsers", "GET, POST"),
    ] {
        let response = handle_control_request(&plane, method, path, &json_headers(), b"{}");
        assert_eq!(response.status, 405, "{method} {path}");
        assert_eq!(response.header("allow"), Some(allow), "{method} {path}");
    }

    let headers_text: Vec<(String, String)> = vec![("Content-Type".into(), "text/plain".into())];
    let response = handle_control_request(&plane, "POST", "/agent/task", &headers_text, b"{}");
    assert_eq!(response.status, 415);
    let response = handle_control_request(&plane, "POST", "/agent/task", &[], b"{}");
    assert_eq!(response.status, 415);
    let response =
        handle_control_request(&plane, "POST", "/agent/task", &json_headers(), b"{not json");
    assert_eq!(response.status, 400);
    let response = handle_control_request(&plane, "POST", "/agent/task", &json_headers(), b"[]");
    assert_eq!(response.status, 400);
    let oversized = vec![b' '; MAX_HTTP_BODY_BYTES + 1];
    let response =
        handle_control_request(&plane, "POST", "/agent/task", &json_headers(), &oversized);
    assert_eq!(response.status, 413);
}

#[test]
fn control_plane_http_auth_origin_and_flow() {
    struct Fixture;
    impl ToolHandler for Fixture {
        fn call(&self, name: &str, _args: &Value) -> Result<ToolResult, ToolError> {
            Ok(ToolResult {
                content: name.into(),
                structured_content: None,
                is_error: false,
            })
        }
    }
    static FIXTURE: Fixture = Fixture;

    struct Running {
        addr: std::net::SocketAddr,
        shutdown: Arc<AtomicBool>,
        handle: Option<JoinHandle<()>>,
    }
    impl Running {
        fn start(http: McpHttpServer) -> Self {
            let addr = http.local_addr();
            let shutdown = Arc::new(AtomicBool::new(false));
            let stop = shutdown.clone();
            let handle = thread::spawn(move || {
                http.run_until(&McpServer::new(&FIXTURE), stop).unwrap();
            });
            Self {
                addr,
                shutdown,
                handle: Some(handle),
            }
        }
        fn stop(mut self) {
            self.shutdown.store(true, Ordering::Relaxed);
            if let Some(handle) = self.handle.take() {
                handle.join().unwrap();
            }
        }
    }
    impl Drop for Running {
        fn drop(&mut self) {
            self.shutdown.store(true, Ordering::Relaxed);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    let runtime = Arc::new(FakeRuntime::new(
        true,
        vec![Ok(done_update(&["observe"]))],
        vec![],
    ));
    let plane = ControlPlane::new(runtime)
        .with_providers(vec![json!({"name": "p"})])
        .with_guides(vec![json!({"id": "g"})]);
    let token = "t".repeat(32);
    let policy = HttpPolicy::default()
        .with_bearer_token(&token)
        .unwrap()
        .with_sse_keep_alive(Duration::from_millis(20));
    let http = McpHttpServer::bind_loopback(0)
        .unwrap()
        .with_timeout(Duration::from_secs(2))
        .with_policy(policy)
        .with_control_plane(plane);
    let running = Running::start(http);
    let addr = running.addr;

    let mut client = Client::new(addr);
    client.send_str(&post_raw(
        "/agent/task",
        &valid_body().to_string(),
        "Connection: close\r\nContent-Type: application/json\r\n",
    ));
    let (head, _) = client.read_response().unwrap();
    assert_eq!(head.status, 401);
    assert_eq!(head.header("www-authenticate"), Some("Bearer"));

    let mut client = Client::new(addr);
    client.send_str(&post_raw(
        "/agent/task",
        &valid_body().to_string(),
        &format!(
            "Connection: close\r\nContent-Type: application/json\r\nOrigin: http://evil.example\r\nAuthorization: Bearer {token}\r\n"
        ),
    ));
    let (head, _) = client.read_response().unwrap();
    assert_eq!(head.status, 403);

    let mut client = Client::new(addr);
    client.send_str(&post_raw(
        "/agent/task",
        &valid_body().to_string(),
        &format!(
            "Connection: close\r\nContent-Type: application/json\r\nOrigin: http://localhost:3000\r\nAuthorization: Bearer {token}\r\n"
        ),
    ));
    let (head, raw) = client.read_response().unwrap();
    assert_eq!(head.status, 200);
    let body: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(body["status"], "done");
    assert_eq!(body["task_id"], "task-1");
    assert!(!String::from_utf8_lossy(&raw).contains(&token));

    for (path, expected) in [
        ("/agent/task", "done"),
        ("/providers", "p"),
        ("/guides", "g"),
    ] {
        let mut client = Client::new(addr);
        client.send_str(&get_raw(
            path,
            &format!("Connection: close\r\nAuthorization: Bearer {token}\r\n"),
        ));
        let (head, raw) = client.read_response().unwrap();
        assert_eq!(head.status, 200, "{path}");
        let body: Value = serde_json::from_slice(&raw).unwrap();
        if path == "/agent/task" {
            assert_eq!(body["status"], expected);
        } else if path == "/providers" {
            assert_eq!(body["providers"][0]["name"], expected);
        } else {
            assert_eq!(body["guides"][0]["id"], expected);
        }
    }

    let mut client = Client::new(addr);
    client.send_str(&get_raw(
        "/agent",
        &format!("Connection: close\r\nAuthorization: Bearer {token}\r\n"),
    ));
    let (head, raw) = client.read_response().unwrap();
    assert_eq!(head.status, 501);
    let body: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(body["error"]["code"], "not_implemented");

    let mut client = Client::new(addr);
    client.send_str(&post_raw(
        "/agent/task",
        "{}",
        &format!(
            "Connection: close\r\nContent-Type: text/plain\r\nAuthorization: Bearer {token}\r\n"
        ),
    ));
    let (head, _) = client.read_response().unwrap();
    assert_eq!(head.status, 415);

    let mut client = Client::new(addr);
    client.send_str(&get_raw("/health", "Connection: close\r\n"));
    let (head, raw) = client.read_response().unwrap();
    assert_eq!(head.status, 200);
    assert_eq!(
        serde_json::from_slice::<Value>(&raw).unwrap()["status"],
        "ok"
    );
    running.stop();
}

#[test]
fn task_stop_route_stops_active_task_and_validates_body() {
    assert_eq!(parse_stop_request(&json_headers(), b"").unwrap(), None);
    assert_eq!(parse_stop_request(&json_headers(), b"{}").unwrap(), None);
    assert_eq!(
        parse_stop_request(&json_headers(), br#"{"task_id":"task-1"}"#).unwrap(),
        Some("task-1".to_string())
    );
    for body in [
        &br#"{"task_id":""}"#[..],
        &br#"{"task_id":1}"#[..],
        &br#"{"task_id":"a","extra":1}"#[..],
        &br#"{"task_id":"bad\nid"}"#[..],
    ] {
        let error = parse_stop_request(&json_headers(), body).unwrap_err();
        assert_eq!(error.status, 400, "{:?}", String::from_utf8_lossy(body));
    }

    let runtime = Arc::new(FakeRuntime::new(true, vec![Ok(running_update())], vec![]));
    let plane = ControlPlane::new(runtime);
    let (status, body) = send(&plane, "POST", "/agent/task", Some(valid_body()));
    assert_eq!(status, 200);
    assert_eq!(body["status"], "running");

    let (status, body) = send(
        &plane,
        "POST",
        "/agent/task/stop",
        Some(json!({"task_id": "other"})),
    );
    assert_eq!(status, 409);
    assert_eq!(body["error"]["code"], "task_mismatch");

    let (status, body) = send(&plane, "POST", "/agent/stop", None);
    assert_eq!(status, 200);
    assert_eq!(body["stopped"], true);
    assert_eq!(body["status"], "stopped");
    assert_eq!(body["task_id"], "task-1");

    let (status, body) = send(&plane, "POST", "/agent/task/stop", Some(json!({})));
    assert_eq!(status, 200);
    assert_eq!(body["stopped"], false);
    assert_eq!(body["status"], "stopped");

    let (status, body) = send(&plane, "GET", "/agent/task/stop", None);
    assert_eq!(status, 405);
    assert!(body.is_null());
}

trait PlaneTestExt {
    fn status_json_for_test(&self) -> Value;
}

impl PlaneTestExt for ControlPlane {
    fn status_json_for_test(&self) -> Value {
        let response = handle_control_request(self, "GET", "/agent/task", &json_headers(), b"");
        serde_json::from_slice(&response.body).unwrap_or(Value::Null)
    }
}
