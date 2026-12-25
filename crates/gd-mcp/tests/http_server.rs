use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use gd_mcp::http::{MAX_HTTP_BODY_BYTES, MAX_HTTP_HEADERS};
use gd_mcp::http_server::McpHttpServer;
use gd_mcp::{McpServer, ToolError, ToolHandler, ToolResult, DEFAULT_HTTP_TIMEOUT};
use serde_json::{json, Value};

const IO_TIMEOUT: Duration = Duration::from_secs(5);

struct Fixture;
impl ToolHandler for Fixture {
    fn call(&self, name: &str, args: &Value) -> Result<ToolResult, ToolError> {
        let (content, structured) = match name {
            "status" => (
                "ready".to_string(),
                Some(json!({"mode": args.get("mode").cloned().unwrap_or(Value::Null)})),
            ),
            "act" => return Err(ToolError::new("blocked_readonly", "readonly mode")),
            _ => (format!("ran {name}"), None),
        };
        Ok(ToolResult {
            content,
            structured_content: structured,
            is_error: false,
        })
    }
}

static FIXTURE: Fixture = Fixture;

struct Running {
    addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    handle: Option<JoinHandle<std::io::Result<()>>>,
}

impl Running {
    fn start() -> Self {
        Self::start_with(DEFAULT_HTTP_TIMEOUT)
    }

    fn start_with(timeout: Duration) -> Self {
        let http = McpHttpServer::bind_loopback(0)
            .unwrap()
            .with_timeout(timeout);
        let addr = http.local_addr();
        assert!(addr.ip().is_loopback());
        let shutdown = Arc::new(AtomicBool::new(false));
        let stop = shutdown.clone();
        let handle = thread::spawn(move || http.run_until(&McpServer::new(&FIXTURE), stop));
        Self {
            addr,
            shutdown,
            handle: Some(handle),
        }
    }

    fn stop(mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        self.handle.take().unwrap().join().unwrap().unwrap();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            self.shutdown.store(true, Ordering::Relaxed);
            let _ = handle.join();
        }
    }
}

fn send(addr: SocketAddr, raw: &[u8]) -> String {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream.set_read_timeout(Some(IO_TIMEOUT)).unwrap();
    stream.set_write_timeout(Some(IO_TIMEOUT)).unwrap();
    stream.write_all(raw).unwrap();
    stream.shutdown(Shutdown::Write).unwrap();
    let mut out = Vec::new();
    stream.read_to_end(&mut out).unwrap();
    String::from_utf8(out).unwrap()
}

fn post(addr: SocketAddr, body: &str) -> String {
    let raw = format!(
        "POST /mcp HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\n\r\n{}",
        body.len(),
        body
    );
    send(addr, raw.as_bytes())
}

struct Response {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl Response {
    fn parse(raw: &str) -> Self {
        let (head, body) = raw.split_once("\r\n\r\n").expect("http response");
        let mut lines = head.split("\r\n");
        let status_line = lines.next().unwrap();
        assert!(status_line.starts_with("HTTP/1.1 "));
        let status = status_line.split(' ').nth(1).unwrap().parse().unwrap();
        let headers = lines
            .map(|line| {
                let (name, value) = line.split_once(": ").unwrap();
                (name.to_ascii_lowercase(), value.to_string())
            })
            .collect();
        Self {
            status,
            headers,
            body: body.to_string(),
        }
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

#[test]
fn post_over_tcp_matches_stdio_responses() {
    let running = Running::start();
    let direct = McpServer::new(&FIXTURE);
    let requests = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"status","arguments":{"mode":"dry-run"}}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"act","arguments":{}}}"#,
    ];
    let mut bodies = Vec::new();
    for body in requests {
        let resp = Response::parse(&post(running.addr, body));
        assert_eq!(resp.status, 200, "{body}");
        assert_eq!(resp.header("content-type"), Some("application/json"));
        assert_eq!(resp.header("connection"), Some("close"));
        assert_eq!(resp.body, direct.handle_line(body).unwrap());
        bodies.push(serde_json::from_str::<Value>(&resp.body).unwrap());
    }
    assert_eq!(bodies[0]["result"]["serverInfo"]["name"], "goldendive");
    assert_eq!(bodies[1]["result"]["tools"].as_array().unwrap().len(), 16);
    assert_eq!(bodies[2]["result"]["structuredContent"]["mode"], "dry-run");
    assert_eq!(bodies[3]["result"]["isError"], true);

    let ping = r#"{"jsonrpc":"2.0","id":5,"method":"ping"}"#;
    let raw = format!(
        "POST /mcp HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nAuthorization: Bearer top-secret\r\nCookie: s=secret\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\n\r\n{}",
        ping.len(),
        ping
    );
    let raw_resp = send(running.addr, raw.as_bytes());
    assert!(raw_resp.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(!raw_resp.contains("top-secret") && !raw_resp.contains("secret"));
    running.stop();
}

#[test]
fn notification_and_unsupported_methods() {
    let running = Running::start();
    let note = Response::parse(&post(
        running.addr,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
    ));
    assert_eq!((note.status, note.body.as_str()), (202, ""));
    assert_eq!(note.header("content-length"), Some("0"));
    assert_eq!(note.header("connection"), Some("close"));

    let get = Response::parse(&send(
        running.addr,
        b"GET /mcp HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
    ));
    assert_eq!((get.status, get.body.as_str()), (406, ""));
    assert_eq!(get.header("connection"), Some("close"));

    let no_session = Response::parse(&send(
        running.addr,
        b"GET /mcp HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nAccept: text/event-stream\r\n\r\n",
    ));
    assert_eq!(no_session.status, 400);
    assert_eq!(
        serde_json::from_str::<Value>(&no_session.body).unwrap()["error"]["code"],
        gd_mcp::jsonrpc::INVALID_REQUEST
    );

    let other = Response::parse(&send(
        running.addr,
        b"GET /other HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
    ));
    assert_eq!(other.status, 404);
    running.stop();
}

#[test]
fn malformed_bounds_and_chunked_are_rejected() {
    let running = Running::start();
    for raw in [
        "BROKEN\r\n\r\n",
        "POST /mcp HTTP/2.0\r\n\r\n",
        "POST /mcp HTTP/1.1\r\nBad Header: x\r\n\r\n",
        "POST /mcp HTTP/1.1\r\nContent-Length: 5\r\nContent-Length: 5\r\n\r\n{}",
    ] {
        let resp = Response::parse(&send(running.addr, raw.as_bytes()));
        assert_eq!(resp.status, 400, "{raw:?}");
        assert_eq!(resp.header("connection"), Some("close"));
    }

    let oversized = format!(
        "POST /mcp HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\n\r\n",
        MAX_HTTP_BODY_BYTES + 1
    );
    assert_eq!(
        Response::parse(&send(running.addr, oversized.as_bytes())).status,
        413
    );

    let ping = r#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#;
    let chunked = format!(
        "POST /mcp HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nAccept: application/json\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{}\r\n0\r\n\r\n",
        8,
        &ping[..8]
    );
    let chunked_resp = Response::parse(&send(running.addr, chunked.as_bytes()));
    assert_eq!(chunked_resp.status, 400);
    let complete = format!(
        "POST /mcp HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nAccept: application/json\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{}\r\n{:x}\r\n{}\r\n0\r\n\r\n",
        8,
        &ping[..8],
        ping.len() - 8,
        &ping[8..]
    );
    let resp = Response::parse(&send(running.addr, complete.as_bytes()));
    assert_eq!(resp.status, 200);
    assert_eq!(serde_json::from_str::<Value>(&resp.body).unwrap()["id"], 9);

    let empty_chunked = "POST /mcp HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nAccept: application/json\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n";
    assert_eq!(
        Response::parse(&send(running.addr, empty_chunked.as_bytes())).status,
        400
    );
    let unsupported = "POST /mcp HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nAccept: application/json\r\nTransfer-Encoding: gzip\r\n\r\n";
    assert_eq!(
        Response::parse(&send(running.addr, unsupported.as_bytes())).status,
        501
    );
    let smuggling = "POST /mcp HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: 2\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n";
    assert_eq!(
        Response::parse(&send(running.addr, smuggling.as_bytes())).status,
        400
    );
    let malformed_chunk = "POST /mcp HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nAccept: application/json\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n";
    assert_eq!(
        Response::parse(&send(running.addr, malformed_chunk.as_bytes())).status,
        400
    );

    let many: String = (0..=MAX_HTTP_HEADERS)
        .map(|i| format!("X-{i}: v\r\n"))
        .collect();
    let raw = format!("POST /mcp HTTP/1.1\r\nHost: localhost\r\n{many}\r\n");
    assert_eq!(
        Response::parse(&send(running.addr, raw.as_bytes())).status,
        431
    );

    let ping = r#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#;
    assert_eq!(Response::parse(&post(running.addr, ping)).status, 200);
    running.stop();
}

#[test]
fn truncated_body_and_read_timeout_close_connection() {
    let running = Running::start();
    let truncated = "POST /mcp HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: 10\r\n\r\n{}";
    let resp = Response::parse(&send(running.addr, truncated.as_bytes()));
    assert_eq!(
        (resp.status, resp.header("connection")),
        (400, Some("close"))
    );
    running.stop();

    let slow = Running::start_with(Duration::from_millis(100));
    let mut stream = TcpStream::connect(slow.addr).unwrap();
    stream.set_read_timeout(Some(IO_TIMEOUT)).unwrap();
    stream
        .write_all(b"POST /mcp HTTP/1.1\r\nHost: localhost\r\n")
        .unwrap();
    let mut buf = [0u8; 16];
    assert_eq!(stream.read(&mut buf).unwrap(), 0);
    slow.stop();
}

#[test]
fn serve_one_handles_one_connection() {
    let http = McpHttpServer::bind_loopback(0).unwrap();
    let addr = http.local_addr();
    let handle = thread::spawn(move || http.serve_one(&McpServer::new(&FIXTURE)));
    let resp = Response::parse(&post(addr, r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#));
    assert_eq!(resp.status, 200);
    handle.join().unwrap().unwrap();
}
