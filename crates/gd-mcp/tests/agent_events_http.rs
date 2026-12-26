#[path = "support/mod.rs"]
mod support;

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use gd_mcp::control_plane::{AgentTaskRequest, AgentTaskRuntime, ControlError, TaskUpdate};
use gd_mcp::{
    AgentTaskStatus, ControlPlane, HttpPolicy, McpHttpServer, McpServer, ToolError, ToolHandler,
    ToolResult,
};
use serde_json::{json, Value};
use support::Client;

struct Fixture;
impl ToolHandler for Fixture {
    fn call(&self, _name: &str, _args: &Value) -> Result<ToolResult, ToolError> {
        Ok(ToolResult {
            content: "ok".into(),
            structured_content: None,
            is_error: false,
        })
    }
}
static FIXTURE: Fixture = Fixture;

struct DoneRuntime;
impl AgentTaskRuntime for DoneRuntime {
    fn begin(
        &self,
        _task_id: &str,
        _request: &AgentTaskRequest,
    ) -> Result<TaskUpdate, ControlError> {
        Ok(TaskUpdate::new(AgentTaskStatus::Done))
    }
    fn approve(
        &self,
        _task_id: &str,
        _approval_id: &str,
        _approved: bool,
    ) -> Result<TaskUpdate, ControlError> {
        Err(ControlError::conflict("no_pending_approval", "none"))
    }
}

struct Running {
    addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Running {
    fn start(control: ControlPlane) -> Self {
        let http = McpHttpServer::bind_loopback(0)
            .unwrap()
            .with_timeout(Duration::from_secs(2))
            .with_policy(HttpPolicy::default())
            .with_control_plane(control);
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

fn sse_frame_json(frame: &str) -> Value {
    let data: String = frame
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .collect::<Vec<_>>()
        .join("\n");
    serde_json::from_str(&data).unwrap_or(Value::Null)
}

fn get_headers(addr: SocketAddr, path: &str, headers: &str) -> (u16, Vec<(String, String)>, Value) {
    let mut client = Client::new(addr);
    client.send_str(&format!(
        "GET {path} HTTP/1.1\r\nHost: localhost\r\n{headers}Connection: close\r\n\r\n"
    ));
    let (head, body) = client.read_response().expect("response");
    let value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (head.status, head.headers, value)
}

fn post_task(addr: SocketAddr) -> (u16, Value) {
    let mut client = Client::new(addr);
    let body = json!({"instruction": "click it", "apps": ["Safari"]}).to_string();
    client.send_str(&format!(
        "POST /agent/task HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    ));
    let (head, body) = client.read_response().expect("response");
    (
        head.status,
        serde_json::from_slice(&body).unwrap_or(Value::Null),
    )
}

#[test]
fn agent_events_stream_task_lifecycle_and_replays_from_last_event_id() {
    let plane = ControlPlane::default().with_runtime(Arc::new(DoneRuntime));
    let running = Running::start(plane.clone());
    let addr = running.addr;

    // Connect before starting a task so the live event is pushed.
    let mut stream = Client::new(addr);
    stream.send_str(
        "GET /agent/events HTTP/1.1\r\nHost: localhost\r\nAccept: text/event-stream\r\n\r\n",
    );
    let head = stream.read_head().expect("sse head");
    assert_eq!(head.status, 200);
    assert_eq!(head.header("content-type"), Some("text/event-stream"));
    assert!(head
        .header("transfer-encoding")
        .is_some_and(|value| value.contains("chunked")));

    let (status, task) = post_task(addr);
    assert_eq!(status, 200, "{task}");
    assert_eq!(task["task_id"], "task-1");

    let frame = stream.read_sse_frame().expect("task frame");
    assert!(frame.contains("id: 1"), "{frame}");
    assert!(frame.contains("event: task.started"), "{frame}");
    let data = sse_frame_json(&frame);
    assert_eq!(data["protocol"], "goldendive.agent-events.v1");
    assert_eq!(data["event"], "task.started");
    assert_eq!(data["seq"], 1);
    assert_eq!(data["task_id"], "task-1");
    assert_eq!(data["run_id"], "task-1");
    assert_eq!(data["data"]["status"], "done");
    drop(stream);

    // A fresh subscriber with Last-Event-ID replays only newer events.
    let mut replay = Client::new(addr);
    replay.send_str(
        "GET /agent/events?run_id=task-1 HTTP/1.1\r\nHost: localhost\r\nAccept: text/event-stream\r\nLast-Event-ID: 0\r\n\r\n",
    );
    let head = replay.read_head().expect("replay head");
    assert_eq!(head.status, 200);
    let frame = replay.read_sse_frame().expect("replayed frame");
    assert!(frame.contains("id: 1"), "{frame}");
    assert!(frame.contains("event: task.started"), "{frame}");

    let mut after = Client::new(addr);
    after.send_str(
        "GET /agent/events?run_id=task-1 HTTP/1.1\r\nHost: localhost\r\nAccept: text/event-stream\r\nLast-Event-ID: 1\r\n\r\n",
    );
    let head = after.read_head().expect("after head");
    assert_eq!(head.status, 200);
    // Publish a live event; filtered task id matches.
    plane
        .agent_events()
        .publish("task-1", "task.stopped", json!({"stopped": true}));
    let frame = after.read_sse_frame().expect("live frame");
    assert!(frame.contains("id: 2"), "{frame}");
    assert!(frame.contains("event: task.stopped"), "{frame}");
    let data = sse_frame_json(&frame);
    assert_eq!(data["task_id"], "task-1");
    assert_eq!(data["data"]["stopped"], true);

    running.stop();
}

#[test]
fn agent_events_validates_method_accept_query_and_filters() {
    let plane = ControlPlane::default();
    let running = Running::start(plane.clone());
    let addr = running.addr;

    let (status, headers, body) =
        get_headers(addr, "/agent/events", "Accept: application/json\r\n");
    assert_eq!(status, 406);
    assert_eq!(body["error"]["code"], "sse_required");
    assert!(headers
        .iter()
        .any(|(name, value)| name == "content-type" && value == "application/json"));

    // Origin header is rejected for agent control routes.
    let (status, _, _) = get_headers(
        addr,
        "/agent/events",
        "Accept: text/event-stream\r\nOrigin: http://evil.example\r\n",
    );
    assert_eq!(status, 403);

    let (status, _, body) = get_headers(
        addr,
        "/agent/events?other=1",
        "Accept: text/event-stream\r\n",
    );
    assert_eq!(status, 400);
    assert_eq!(body["error"]["code"], "invalid_args");
    let (status, _, body) = get_headers(
        addr,
        "/agent/events?run_id=",
        "Accept: text/event-stream\r\n",
    );
    assert_eq!(status, 400);
    assert_eq!(body["error"]["code"], "invalid_args");

    let mut client = Client::new(addr);
    client.send_str("POST /agent/events HTTP/1.1\r\nHost: localhost\r\nAccept: text/event-stream\r\nContent-Length: 0\r\n\r\n");
    let head = client.read_head().expect("head");
    assert_eq!(head.status, 405);
    assert_eq!(head.header("allow"), Some("GET"));

    // Filter excludes other task ids; encoded run_id is accepted.
    let mut filtered = Client::new(addr);
    filtered.send_str(
        "GET /agent/events?run_id=task%2D1 HTTP/1.1\r\nHost: localhost\r\nAccept: text/event-stream\r\n\r\n",
    );
    let head = filtered.read_head().expect("filtered head");
    assert_eq!(head.status, 200);
    plane
        .agent_events()
        .publish("task-2", "task.started", json!({"status": "running"}));
    plane
        .agent_events()
        .publish("task-1", "task.started", json!({"status": "running"}));
    let frame = filtered.read_sse_frame().expect("filtered frame");
    let data = sse_frame_json(&frame);
    assert_eq!(data["task_id"], "task-1");
    assert_eq!(data["seq"], 2);

    running.stop();
}
