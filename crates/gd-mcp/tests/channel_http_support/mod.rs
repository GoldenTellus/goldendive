//! Shared HTTP fixture/helpers for channel route tests.
#![allow(dead_code)]

use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::support::Client;
use gd_mcp::{
    ControlPlane, HttpPolicy, McpHttpServer, McpServer, ToolError, ToolHandler, ToolResult,
};
use serde_json::Value;

pub static NEXT: AtomicU64 = AtomicU64::new(1);

pub struct Fixture;
impl ToolHandler for Fixture {
    fn call(&self, name: &str, _args: &Value) -> Result<ToolResult, ToolError> {
        Ok(ToolResult {
            content: format!("ran {name}"),
            structured_content: None,
            is_error: false,
        })
    }
}
pub static FIXTURE: Fixture = Fixture;

pub struct TempDir(pub PathBuf);
impl TempDir {
    pub fn new(name: &str) -> Self {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "gd-channel-http-{}-{id}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub struct Running {
    pub addr: SocketAddr,
    pub shutdown: Arc<AtomicBool>,
    pub handle: Option<JoinHandle<()>>,
}

impl Running {
    pub fn start(control: ControlPlane, policy: HttpPolicy) -> Self {
        let http = McpHttpServer::bind_loopback(0)
            .unwrap()
            .with_timeout(Duration::from_secs(2))
            .with_policy(policy)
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

    pub fn stop(mut self) {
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

pub fn request(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> (u16, Vec<(String, String)>, Value, String) {
    let mut client = Client::new(addr);
    let mut raw = format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
    for (name, value) in headers {
        raw.push_str(&format!("{name}: {value}\r\n"));
    }
    if let Some(body) = body {
        raw.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
    } else {
        raw.push_str("\r\n");
    }
    client.send_str(&raw);
    let (head, body) = client.read_response().expect("response");
    let text = String::from_utf8_lossy(&body).into_owned();
    let parsed = serde_json::from_str(&text).unwrap_or(Value::Null);
    (head.status, head.headers, parsed, text)
}

pub fn json_request(
    addr: SocketAddr,
    method: &str,
    path: &str,
    body: &Value,
    extra: &[(&str, &str)],
) -> (u16, Value, String) {
    let text = body.to_string();
    let mut headers = vec![("Content-Type", "application/json")];
    headers.extend_from_slice(extra);
    let (status, _, parsed, raw) = request(addr, method, path, &headers, Some(&text));
    (status, parsed, raw)
}
