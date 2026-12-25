#[path = "support/mod.rs"]
mod support;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use gd_mcp::clock::ManualClock;
use gd_mcp::{
    HttpPolicy, McpHttpServer, McpServer, McpSessionStore, SessionConfig, SessionPolicy, ToolError,
    ToolHandler, ToolResult,
};
use serde_json::{json, Value};
use support::*;

struct Fixture;
impl ToolHandler for Fixture {
    fn call(&self, name: &str, args: &Value) -> Result<ToolResult, ToolError> {
        if name == "status" {
            Ok(ToolResult {
                content: "ready".into(),
                structured_content: Some(
                    json!({"mode": args.get("mode").cloned().unwrap_or(Value::Null)}),
                ),
                is_error: false,
            })
        } else {
            Ok(ToolResult {
                content: format!("ran {name}"),
                structured_content: None,
                is_error: false,
            })
        }
    }
}
static FIXTURE: Fixture = Fixture;

struct Running {
    addr: std::net::SocketAddr,
    shutdown: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    sessions: McpSessionStore,
}

impl Running {
    fn start(http: McpHttpServer, sessions: McpSessionStore) -> Self {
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
            sessions,
        }
    }

    fn default() -> Self {
        let store = McpSessionStore::new(SessionConfig::default());
        let http = McpHttpServer::bind_loopback(0)
            .unwrap()
            .with_timeout(Duration::from_secs(2))
            .with_sessions(store.clone());
        Self::start(http, store)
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

fn send_ping(addr: std::net::SocketAddr, id: u64, headers: &str) -> (Head, Value) {
    let mut client = Client::new(addr);
    let body = ping_body(id);
    client.send_str(&post_raw(
        "/mcp",
        &body,
        &format!("Connection: close\r\nContent-Type: application/json\r\nAccept: application/json\r\n{headers}"),
    ));
    let (head, raw) = client.read_response().unwrap();
    let value = serde_json::from_slice(&raw).unwrap_or(Value::Null);
    (head, value)
}

fn initialize(addr: std::net::SocketAddr, extra: &str) -> (Head, Value) {
    let mut client = Client::new(addr);
    client.send_str(&post_raw(
        "/mcp",
        initialize_body(),
        &format!("Connection: close\r\nContent-Type: application/json\r\nAccept: application/json\r\n{extra}"),
    ));
    let (head, raw) = client.read_response().unwrap();
    let value = serde_json::from_slice(&raw).unwrap_or(Value::Null);
    (head, value)
}

fn session_id(addr: std::net::SocketAddr) -> String {
    let (head, value) = initialize(addr, "");
    assert_eq!(head.status, 200);
    assert_eq!(value["result"]["serverInfo"]["name"], "goldendive");
    head.header("mcp-session-id")
        .expect("initialize issues Mcp-Session-Id")
        .to_string()
}

fn delete(addr: std::net::SocketAddr, id: &str) -> Head {
    let mut client = Client::new(addr);
    client.send_str(&delete_raw(
        "/mcp",
        &format!("Connection: close\r\nMcp-Session-Id: {id}\r\n"),
    ));
    client.read_response().unwrap().0
}

#[test]
fn session_issue_reuse_expiry_and_delete() {
    let clock = Arc::new(ManualClock::new());
    let store = McpSessionStore::with_clock(
        SessionConfig {
            ttl: Duration::from_secs(10),
            ..SessionConfig::default()
        },
        clock.clone(),
    );
    let http = McpHttpServer::bind_loopback(0)
        .unwrap()
        .with_sessions(store.clone());
    let running = Running::start(http, store);
    let addr = running.addr;

    let id = session_id(addr);
    assert_eq!(id.len(), 32);
    assert!(id.bytes().all(|b| b.is_ascii_hexdigit()));
    let (head, ping) = send_ping(addr, 2, &format!("Mcp-Session-Id: {id}\r\n"));
    assert_eq!(head.status, 200);
    assert_eq!(ping["id"], 2);
    assert_eq!(head.header("mcp-session-id"), None);
    assert_eq!(running.sessions.validate(&id).unwrap().id, id);

    let (head, _) = send_ping(addr, 3, "Mcp-Session-Id: unknown-session\r\n");
    assert_eq!(head.status, 404);
    let (head, _) = send_ping(addr, 3, "");
    assert_eq!(head.status, 200, "optional sessions allow stateless POST");

    assert_eq!(delete(addr, &id).status, 200);
    assert_eq!(delete(addr, &id).status, 404);
    let (head, _) = send_ping(addr, 4, &format!("Mcp-Session-Id: {id}\r\n"));
    assert_eq!(head.status, 404);
    let mut client = Client::new(addr);
    client.send_str(&get_raw(
        "/mcp",
        &format!("Connection: close\r\nAccept: text/event-stream\r\nMcp-Session-Id: {id}\r\n"),
    ));
    assert_eq!(client.read_head().unwrap().status, 404);

    let expiring = session_id(addr);
    clock.advance(Duration::from_secs(11));
    let (head, _) = send_ping(addr, 5, &format!("Mcp-Session-Id: {expiring}\r\n"));
    assert_eq!(head.status, 404);
    assert_eq!(running.sessions.session_count(), 0);

    let reused = session_id(addr);
    let (head, value) = initialize(addr, &format!("Mcp-Session-Id: {reused}\r\n"));
    assert_eq!(head.status, 200);
    assert_eq!(head.header("mcp-session-id"), Some(reused.as_str()));
    assert_eq!(value["result"]["serverInfo"]["name"], "goldendive");
    let (head, _) = send_ping(addr, 6, &format!("Mcp-Session-Id: {reused}\r\n"));
    assert_eq!(head.status, 200);
    running.stop();
}

#[test]
fn required_sessions_reject_missing_ids() {
    let store = McpSessionStore::new(SessionConfig::default());
    let policy = HttpPolicy::default().with_session_policy(SessionPolicy::Required);
    let http = McpHttpServer::bind_loopback(0)
        .unwrap()
        .with_policy(policy)
        .with_sessions(store.clone());
    let running = Running::start(http, store);
    let addr = running.addr;
    let (head, value) = send_ping(addr, 1, "");
    assert_eq!(head.status, 400);
    assert_eq!(value["error"]["code"], gd_mcp::jsonrpc::INVALID_REQUEST);

    let (head, _) = initialize(addr, "");
    assert_eq!(head.status, 200);
    let id = head.header("mcp-session-id").unwrap().to_string();
    let (head, _) = send_ping(addr, 2, &format!("Mcp-Session-Id: {id}\r\n"));
    assert_eq!(head.status, 200);

    let mut client = Client::new(addr);
    client.send_str(&post_raw(
        "/mcp",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "Connection: close\r\nContent-Type: application/json\r\nAccept: application/json\r\n",
    ));
    assert_eq!(client.read_head().unwrap().status, 400);
    let mut client = Client::new(addr);
    client.send_str(&post_raw(
        "/mcp",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        &format!("Connection: close\r\nContent-Type: application/json\r\nAccept: application/json\r\nMcp-Session-Id: {id}\r\n"),
    ));
    assert_eq!(client.read_head().unwrap().status, 202);
    running.stop();
}

#[test]
fn stateless_policy_refuses_get_and_delete() {
    let store = McpSessionStore::new(SessionConfig::default());
    let policy = HttpPolicy::default().with_session_policy(SessionPolicy::Stateless);
    let http = McpHttpServer::bind_loopback(0)
        .unwrap()
        .with_policy(policy)
        .with_sessions(store.clone());
    let running = Running::start(http, store);
    let addr = running.addr;
    let (head, _) = initialize(addr, "");
    assert_eq!(head.status, 200);
    assert_eq!(head.header("mcp-session-id"), None);
    for request in [
        get_raw("/mcp", "Connection: close\r\nAccept: text/event-stream\r\n"),
        delete_raw("/mcp", "Connection: close\r\nMcp-Session-Id: x\r\n"),
    ] {
        let mut client = Client::new(addr);
        client.send_str(&request);
        let head = client.read_head().unwrap();
        assert_eq!(head.status, 405);
        assert_eq!(head.header("allow"), Some("POST"));
    }
    running.stop();
}

#[test]
fn get_sse_replays_notifications_keepalive_and_cancels_on_disconnect() {
    let clock = Arc::new(ManualClock::new());
    let store = McpSessionStore::with_clock(
        SessionConfig {
            ttl: Duration::from_secs(30),
            ..SessionConfig::default()
        },
        clock.clone(),
    );
    let policy = HttpPolicy::default().with_sse_keep_alive(Duration::from_millis(30));
    let http = McpHttpServer::bind_loopback(0)
        .unwrap()
        .with_policy(policy)
        .with_sessions(store.clone());
    let running = Running::start(http, store);
    let addr = running.addr;
    let id = session_id(addr);

    running
        .sessions
        .publish_notification(Some(&id), "notifications/progress", Some(json!({"n": 1})))
        .unwrap();
    running
        .sessions
        .publish_notification(Some(&id), "notifications/progress", Some(json!({"n": 2})))
        .unwrap();

    let mut client = Client::new(addr);
    client.send_str(&get_raw(
        "/mcp",
        &format!("Accept: text/event-stream\r\nMcp-Session-Id: {id}\r\nLast-Event-ID: 1\r\n"),
    ));
    let head = client.read_head().expect("SSE response head");
    assert_eq!(head.status, 200);
    assert_eq!(head.header("content-type"), Some("text/event-stream"));
    assert_eq!(head.header("cache-control"), Some("no-cache"));
    assert_eq!(head.header("transfer-encoding"), Some("chunked"));

    let replay = client.read_sse_frame().unwrap();
    assert!(replay.contains("id: 2\n"), "{replay}");
    assert!(replay.contains("event: message\n"), "{replay}");
    assert!(replay.contains(r#""n":2"#), "{replay}");
    assert!(!replay.contains(r#""n":1"#), "{replay}");

    running
        .sessions
        .publish_notification(Some(&id), "notifications/progress", Some(json!({"n": 3})))
        .unwrap();
    let live = client.read_sse_frame().unwrap();
    assert!(
        live.contains("id: 3\n") && live.contains(r#""n":3"#),
        "{live}"
    );

    let mut saw_keepalive = false;
    for _ in 0..10 {
        let frame = client.read_sse_frame().unwrap();
        if frame == ": keep-alive\n\n" {
            saw_keepalive = true;
            break;
        }
    }
    assert!(saw_keepalive, "expected keep-alive comment frame");

    drop(client);
    let deadline = Instant::now() + Duration::from_secs(1);
    while running.sessions.subscriber_count(&id) != 0 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(running.sessions.subscriber_count(&id), 0);
    running.stop();
}

#[test]
fn session_delete_and_expiry_close_open_streams() {
    let clock = Arc::new(ManualClock::new());
    let store = McpSessionStore::with_clock(
        SessionConfig {
            ttl: Duration::from_secs(5),
            ..SessionConfig::default()
        },
        clock.clone(),
    );
    let policy = HttpPolicy::default().with_sse_keep_alive(Duration::from_millis(20));
    let http = McpHttpServer::bind_loopback(0)
        .unwrap()
        .with_policy(policy)
        .with_sessions(store.clone());
    let running = Running::start(http, store);
    let addr = running.addr;

    let id = session_id(addr);
    let mut client = Client::new(addr);
    client.send_str(&get_raw(
        "/mcp",
        &format!("Accept: text/event-stream\r\nMcp-Session-Id: {id}\r\n"),
    ));
    assert_eq!(client.read_head().unwrap().status, 200);
    assert_eq!(delete(addr, &id).status, 200);
    // A keep-alive comment may race with session cancellation; accept any
    // keep-alive comment frames, but no JSON event may arrive after DELETE.
    let mut closed = false;
    for _ in 0..20 {
        match client.read_sse_frame() {
            None => {
                closed = true;
                break;
            }
            Some(frame) => assert_eq!(frame, ": keep-alive\n\n", "unexpected frame after DELETE"),
        }
    }
    assert!(closed, "DELETE terminates stream");
    assert_eq!(running.sessions.subscriber_count(&id), 0);

    let id2 = session_id(addr);
    let mut client = Client::new(addr);
    client.send_str(&get_raw(
        "/mcp",
        &format!("Accept: text/event-stream\r\nMcp-Session-Id: {id2}\r\n"),
    ));
    assert_eq!(client.read_head().unwrap().status, 200);
    clock.advance(Duration::from_secs(6));
    let mut expired_closed = false;
    for _ in 0..40 {
        match client.read_sse_frame() {
            None => {
                expired_closed = true;
                break;
            }
            Some(frame) => assert_eq!(frame, ": keep-alive\n\n", "unexpected frame after expiry"),
        }
    }
    assert!(expired_closed, "expiry terminates stream");
    assert_eq!(running.sessions.subscriber_count(&id2), 0);
    running.stop();
}

#[test]
fn server_shutdown_ends_open_sse_stream() {
    let clock = Arc::new(ManualClock::new());
    let store = McpSessionStore::with_clock(
        SessionConfig {
            ttl: Duration::from_secs(30),
            ..SessionConfig::default()
        },
        clock,
    );
    let policy = HttpPolicy::default().with_sse_keep_alive(Duration::from_millis(20));
    let http = McpHttpServer::bind_loopback(0)
        .unwrap()
        .with_policy(policy)
        .with_sessions(store.clone());
    let running = Running::start(http, store);
    let id = session_id(running.addr);
    let mut client = Client::new(running.addr);
    client.send_str(&get_raw(
        "/mcp",
        &format!("Accept: text/event-stream\r\nMcp-Session-Id: {id}\r\n"),
    ));
    assert_eq!(client.read_head().unwrap().status, 200);
    running.shutdown.store(true, Ordering::Relaxed);
    let mut ended = false;
    for _ in 0..10 {
        if client.read_sse_frame().is_none() {
            ended = true;
            break;
        }
    }
    assert!(ended, "shutdown ends open SSE stream");
    running.stop();
}

#[test]
fn get_validation_headers_and_status_codes() {
    let running = Running::default();
    let addr = running.addr;
    let id = session_id(addr);

    for extra in [
        "Connection: close\r\n",
        "Connection: close\r\nAccept: application/json\r\n",
        "Connection: close\r\nAccept: text/event-stream; q=0\r\n",
    ] {
        let mut client = Client::new(addr);
        client.send_str(&get_raw(
            "/mcp",
            &format!("{extra}Mcp-Session-Id: {id}\r\n"),
        ));
        assert_eq!(client.read_head().unwrap().status, 406);
    }
    let mut client = Client::new(addr);
    client.send_str(&get_raw(
        "/mcp",
        "Connection: close\r\nAccept: */*\r\nMcp-Session-Id: unknown\r\n",
    ));
    assert_eq!(client.read_head().unwrap().status, 404);
    let mut client = Client::new(addr);
    client.send_str(&get_raw(
        "/mcp",
        "Connection: close\r\nAccept: text/event-stream\r\n",
    ));
    let (head, body) = client.read_response().unwrap();
    assert_eq!(head.status, 400);
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap()["error"]["code"],
        gd_mcp::jsonrpc::INVALID_REQUEST
    );
    let mut client = Client::new(addr);
    client.send_str(&delete_raw(
        "/mcp",
        "Connection: close\r\nMcp-Session-Id: unknown\r\n",
    ));
    assert_eq!(client.read_head().unwrap().status, 404);
    let mut client = Client::new(addr);
    client.send_str(&delete_raw("/mcp", "Connection: close\r\n"));
    assert_eq!(client.read_head().unwrap().status, 400);

    let mut client = Client::new(addr);
    client.send_str(
        "PUT /mcp HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
    );
    let head = client.read_head().unwrap();
    assert_eq!(head.status, 405);
    assert_eq!(head.header("allow"), Some("GET, POST, DELETE"));
    running.stop();
}

#[test]
fn chunked_requests_keepalive_and_pipelining() {
    let running = Running::default();
    let addr = running.addr;
    let mut client = Client::new(addr);
    let one = ping_body(1);
    let (a, b) = one.split_at(8);
    let chunked = format!(
        "POST /mcp HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nAccept: application/json\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{}\r\n{:x}\r\n{}\r\n0\r\nX-Trailer: ok\r\n\r\n",
        a.len(),
        a,
        b.len(),
        b
    );
    client.send_str(&chunked);
    let (head, body) = client.read_response().unwrap();
    assert_eq!(head.status, 200);
    assert_eq!(head.header("connection"), Some("keep-alive"));
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["id"], 1);

    let two = ping_body(2);
    client.send_str(&post_raw(
        "/mcp",
        &two,
        "Content-Type: application/json\r\nAccept: application/json\r\n",
    ));
    let (head, body) = client.read_response().unwrap();
    assert_eq!(head.status, 200);
    assert_eq!(head.header("connection"), Some("keep-alive"));
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["id"], 2);

    let three = ping_body(3);
    client.send_str(&post_raw(
        "/mcp",
        &three,
        "Connection: close\r\nContent-Type: application/json\r\nAccept: application/json\r\n",
    ));
    let (head, body) = client.read_response().unwrap();
    assert_eq!(head.status, 200);
    assert_eq!(head.header("connection"), Some("close"));
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["id"], 3);
    assert!(
        client.read_head().is_none(),
        "connection closes after close request"
    );

    let mut pipelined = Client::new(addr);
    let four = ping_body(4);
    let five = ping_body(5);
    let raw =
        format!(
        "{}{}",
        post_raw("/mcp", &four, "Content-Type: application/json\r\nAccept: application/json\r\n"),
        post_raw(
            "/mcp",
            &five,
            "Connection: close\r\nContent-Type: application/json\r\nAccept: application/json\r\n"
        )
    );
    pipelined.send_str(&raw);
    let (head, body) = pipelined.read_response().unwrap();
    assert_eq!(head.status, 200);
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["id"], 4);
    let (head, body) = pipelined.read_response().unwrap();
    assert_eq!(head.header("connection"), Some("close"));
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["id"], 5);

    let oversized = format!(
        "POST /mcp HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nAccept: application/json\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n",
        gd_mcp::http::MAX_HTTP_BODY_BYTES + 1
    );
    let mut client = Client::new(addr);
    client.send_str(&oversized);
    assert_eq!(client.read_head().unwrap().status, 413);
    running.stop();
}

#[test]
fn auth_origin_health_and_rate_limits() {
    let token = "t".repeat(32);
    assert!(HttpPolicy::default().with_bearer_token("short").is_err());
    let store = McpSessionStore::new(SessionConfig::default());
    let policy = HttpPolicy::default()
        .with_bearer_token(&token)
        .unwrap()
        .with_sse_keep_alive(Duration::from_millis(20));
    let health = gd_mcp::HealthInfo::default()
        .with_model("test-model")
        .with_lanes(["shared", "exclusive"])
        .with_ax_trusted(true);
    let http = McpHttpServer::bind_loopback(0)
        .unwrap()
        .with_policy(policy)
        .with_sessions(store.clone())
        .with_health(health);
    let running = Running::start(http, store);
    let addr = running.addr;

    let mut client = Client::new(addr);
    client.send_str(&post_raw(
        "/mcp",
        initialize_body(),
        "Connection: close\r\nContent-Type: application/json\r\nAccept: application/json\r\n",
    ));
    let (head, body) = client.read_response().unwrap();
    assert_eq!(head.status, 401);
    assert_eq!(head.header("www-authenticate"), Some("Bearer"));
    assert!(body.is_empty());
    assert!(!String::from_utf8_lossy(&body).contains(&token));

    let (head, _) = initialize(addr, "Authorization: Bearer wrong\r\n");
    assert_eq!(head.status, 401);
    let (head, _) = initialize(addr, &format!("Authorization: Bearer {token}\r\n"));
    assert_eq!(head.status, 200);
    assert!(head.header("mcp-session-id").is_some());

    let mut client = Client::new(addr);
    client.send_str(&get_raw("/health", "Connection: close\r\n"));
    let (head, body) = client.read_response().unwrap();
    assert_eq!(head.status, 200);
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["model"], "test-model");
    assert_eq!(json["lanes"], json!(["shared", "exclusive"]));
    assert_eq!(json["ax_trusted"], true);
    assert!(json.get("osa").is_some());
    assert!(json.get("anti_detect").is_some());
    assert!(json.get("version").is_some());
    assert_eq!(json["sessions"], 1);
    assert!(!String::from_utf8_lossy(&body).contains(&token));

    let mut client = Client::new(addr);
    client.send_str(&get_raw("/status", "Connection: close\r\n"));
    let (head, body) = client.read_response().unwrap();
    assert_eq!(head.status, 200);
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap()["status"],
        "ok"
    );

    let mut client = Client::new(addr);
    client.send_str(&post_raw("/health", "", "Connection: close\r\n"));
    let head = client.read_head().unwrap();
    assert_eq!(head.status, 405);
    assert_eq!(head.header("allow"), Some("GET"));

    let protected_store = McpSessionStore::new(SessionConfig::default());
    let protected = HttpPolicy::default().with_bearer_token(&token).unwrap();
    let mut protected = protected;
    protected.protect_health = true;
    let http = McpHttpServer::bind_loopback(0)
        .unwrap()
        .with_policy(protected)
        .with_sessions(protected_store.clone());
    let protected = Running::start(http, protected_store);
    let mut client = Client::new(protected.addr);
    client.send_str(&get_raw("/health", "Connection: close\r\n"));
    assert_eq!(client.read_head().unwrap().status, 401);
    let mut client = Client::new(protected.addr);
    client.send_str(&get_raw(
        "/health",
        &format!("Connection: close\r\nAuthorization: Bearer {token}\r\n"),
    ));
    assert_eq!(client.read_head().unwrap().status, 200);
    protected.stop();
    running.stop();

    let running = Running::default();
    let addr = running.addr;
    for origin in [
        "http://localhost:3000",
        "https://127.0.0.1:8443",
        "http://[::1]:5173",
    ] {
        let (head, _) = send_ping(addr, 1, &format!("Origin: {origin}\r\n"));
        assert_eq!(head.status, 200, "{origin}");
    }
    for origin in [
        "http://evil.example",
        "null",
        "http://localhost/path",
        "http://user@localhost",
    ] {
        let (head, _) = send_ping(addr, 1, &format!("Origin: {origin}\r\n"));
        assert_eq!(head.status, 403, "{origin}");
    }
    let mut client = Client::new(addr);
    client.send_str(&get_raw(
        "/health",
        "Connection: close\r\nOrigin: http://evil.example\r\n",
    ));
    assert_eq!(client.read_head().unwrap().status, 403);
    running.stop();

    let store = McpSessionStore::new(SessionConfig::default());
    let policy = HttpPolicy::default().with_rate_limit(gd_mcp::RateLimitConfig {
        max_requests: 2,
        window: Duration::from_secs(10),
    });
    let http = McpHttpServer::bind_loopback(0)
        .unwrap()
        .with_policy(policy)
        .with_sessions(store.clone());
    let limited = Running::start(http, store);
    for id in 1..=2 {
        let (head, _) = send_ping(limited.addr, id, "");
        assert_eq!(head.status, 200);
    }
    let (head, _) = send_ping(limited.addr, 3, "");
    assert_eq!(head.status, 429);
    let retry: u64 = head.header("retry-after").unwrap().parse().unwrap();
    assert!((1..=10).contains(&retry), "{retry}");
    limited.stop();
}

#[test]
fn non_loopback_and_tls_are_explicitly_rejected() {
    for addr in ["0.0.0.0:0", "[::]:0", "192.168.1.5:0"] {
        let parsed: std::net::SocketAddr = addr.parse().unwrap();
        let err = McpHttpServer::bind(parsed).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput, "{addr}");
    }
    let loopback: std::net::SocketAddr = "127.0.0.1:0".parse().unwrap();
    let err = McpHttpServer::bind_tls(loopback).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::Unsupported);
    let tls_supported = gd_mcp::http_server::TLS_SUPPORTED;
    assert!(!tls_supported);
}

#[test]
fn max_connections_is_bounded() {
    let store = McpSessionStore::new(SessionConfig::default());
    let policy = HttpPolicy::default().with_max_connections(1);
    let http = McpHttpServer::bind_loopback(0)
        .unwrap()
        .with_policy(policy)
        .with_timeout(Duration::from_millis(300))
        .with_sessions(store.clone());
    let running = Running::start(http, store);
    let addr = running.addr;

    let slow = Client::new(addr);
    slow.send_str("POST /mcp HTTP/1.1\r\nHost: localhost\r\n");
    thread::sleep(Duration::from_millis(80));

    let mut extra = Client::new(addr);
    extra.send_str(&post_raw(
        "/mcp",
        &ping_body(1),
        "Connection: close\r\nContent-Type: application/json\r\nAccept: application/json\r\n",
    ));
    let head = extra.read_head().unwrap();
    assert_eq!(head.status, 503);
    drop(slow);
    running.stop();
}
