#[path = "support/mod.rs"]
mod support;

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use gd_mcp::channel::{BackendCall, BackendError, ChannelBackend, ChannelConfig, ChannelHub};
use gd_mcp::{
    ControlPlane, HttpPolicy, McpHttpServer, McpServer, ToolError, ToolHandler, ToolResult,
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

fn post_json(addr: SocketAddr, path: &str, body: &Value) -> (u16, Value) {
    let mut client = Client::new(addr);
    let text = body.to_string();
    client.send_str(&format!(
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\n\r\n{}",
        text.len(),
        text
    ));
    let (head, body) = client.read_response().expect("response");
    let value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (head.status, value)
}

fn parse_sse_frame(frame: &str) -> Value {
    let data: String = frame
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .collect::<Vec<_>>()
        .join("\n");
    serde_json::from_str(&data).unwrap_or(Value::Null)
}

#[test]
fn sse_attach_streams_attached_and_call_events() {
    let running = Running::start(ControlPlane::default());
    let addr = running.addr;
    let mut stream = Client::new(addr);
    stream.send_str(
        "GET /channel/attach?version=goldendive.channel.v1&type=claude-code&client=sse-test HTTP/1.1\r\nHost: localhost\r\nAccept: text/event-stream\r\n\r\n",
    );
    let head = stream.read_head().expect("sse head");
    assert_eq!(head.status, 200);
    assert_eq!(head.header("content-type"), Some("text/event-stream"));
    assert!(head
        .header("transfer-encoding")
        .is_some_and(|value| value.contains("chunked")));

    let frame = stream.read_sse_frame().expect("attached frame");
    assert!(frame.contains("event: attached"), "{frame}");
    let attached = parse_sse_frame(&frame);
    assert_eq!(attached["protocol"], "goldendive.channel.v1");
    assert_eq!(attached["event"], "attached");
    let channel_id = attached["data"]["channel"]["channel_id"]
        .as_str()
        .unwrap()
        .to_string();
    let handle = attached["data"]["handle"].as_str().unwrap().to_string();
    assert_eq!(attached["data"]["channel"]["state"], "attached");

    let (status, queued) = post_json(
        addr,
        "/channel/call",
        &json!({
            "version": "goldendive.channel.v1",
            "channel_id": channel_id,
            "handle": handle,
            "name": "observe",
            "arguments": {"app": "Calculator", "secret": "hidden-arg"}
        }),
    );
    assert_eq!(status, 202, "{queued}");
    assert_eq!(queued["status"], "queued");
    let call_id = queued["call_id"].as_str().unwrap().to_string();

    let frame = stream.read_sse_frame().expect("call frame");
    assert!(frame.contains("event: call"), "{frame}");
    let event = parse_sse_frame(&frame);
    assert_eq!(event["event"], "call");
    assert_eq!(event["data"]["call_id"], call_id);
    assert_eq!(event["data"]["tool"], "observe");
    assert_eq!(event["data"]["status"], "queued");
    assert!(!frame.contains("hidden-arg"));
    assert!(event["seq"].as_u64().unwrap() > attached["seq"].as_u64().unwrap());

    drop(stream);
    running.stop();
}

struct FakeBackend;

impl ChannelBackend for FakeBackend {
    fn invoke(&self, call: &BackendCall) -> Result<Value, BackendError> {
        match call.arguments.get("app").and_then(Value::as_str) {
            Some("Slow") => {
                std::thread::sleep(Duration::from_millis(200));
                Ok(json!({"summary": "late"}))
            }
            Some("Reject") => Err(BackendError::Rejected {
                code: "tool_failed",
                message: "nope".into(),
            }),
            _ => Ok(json!({"summary": "ok", "tool": call.tool})),
        }
    }
}

#[test]
fn wired_backend_calls_over_http_return_result_or_timeout() {
    let hub = ChannelHub::new(ChannelConfig::default()).with_backend(Arc::new(FakeBackend));
    let control = ControlPlane::default().with_channel_hub(hub);
    let running = Running::start(control);
    let addr = running.addr;
    let (status, attach) = post_json(
        addr,
        "/channel/attach",
        &json!({"version": "goldendive.channel.v1", "type": "antigravity"}),
    );
    assert_eq!(status, 200);
    assert_eq!(attach["backend"], "wired");
    let channel_id = attach["channel_id"].as_str().unwrap().to_string();
    let handle = attach["handle"].as_str().unwrap().to_string();
    let base = json!({
        "version": "goldendive.channel.v1",
        "channel_id": channel_id,
        "handle": handle,
        "name": "observe"
    });

    let mut ok = base.clone();
    ok["arguments"] = json!({"app": "Calculator"});
    let (status, body) = post_json(addr, "/channel/call", &ok);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["status"], "done");
    assert_eq!(body["result"]["summary"], "ok");
    assert_eq!(body["result"]["tool"], "observe");

    let mut rejected = base.clone();
    rejected["arguments"] = json!({"app": "Reject"});
    let (status, body) = post_json(addr, "/channel/call", &rejected);
    assert_eq!(
        (status, body["error"]["code"].as_str().unwrap()),
        (502, "tool_failed")
    );
    assert_eq!(body["error"]["message"], "nope");

    let mut slow = base;
    slow["arguments"] = json!({"app": "Slow"});
    slow["timeout_ms"] = json!(20);
    let (status, body) = post_json(addr, "/channel/call", &slow);
    assert_eq!(
        (status, body["error"]["code"].as_str().unwrap()),
        (504, "channel_call_timeout")
    );
    running.stop();
}
