mod support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Command, Output};
use std::time::Duration;

use gd_cli::serve::{start, ServeOptions};
use serde_json::{json, Value};
use support::TempDir;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_goldendive")
}

fn run_home(home: &Path, args: &[&str]) -> Output {
    let mut cmd = Command::new(bin());
    cmd.args(args)
        .env("HOME", home)
        .env_remove("GOLDENDIVE_MCP_TOKEN")
        .env_remove("GOLDENDIVE_HELPER_TOKEN")
        .env_remove("GOLDENDIVE_HELPER_SOCKET");
    if cfg!(windows) {
        cmd.env("USERPROFILE", home);
    }
    cmd.output().expect("run goldendive")
}

fn request(
    addr: std::net::SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, String)],
    body: Option<&str>,
) -> (u16, String) {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let mut raw = format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
    for (name, value) in headers {
        raw.push_str(&format!("{name}: {value}\r\n"));
    }
    if let Some(body) = body {
        raw.push_str(&format!(
            "Content-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ));
    } else {
        raw.push_str("\r\n");
    }
    stream.write_all(raw.as_bytes()).unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_str(), ""));
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
    (status, body.to_string())
}

fn rpc_call(
    addr: std::net::SocketAddr,
    token: Option<&str>,
    name: &str,
    arguments: Value,
) -> (u16, Value) {
    let mut headers = Vec::new();
    if let Some(token) = token {
        headers.push(("Authorization", format!("Bearer {token}")));
    }
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {"name": name, "arguments": arguments},
    })
    .to_string();
    let (status, text) = request(addr, "POST", "/mcp", &headers, Some(&body));
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

#[test]
fn serve_wires_client_tokens_hot_reload_and_non_mcp_403() {
    let temp = TempDir::new("serve-tokens");
    let home = temp.path();
    let home_str = home.to_string_lossy().into_owned();
    let created = run_home(
        home,
        &[
            "token",
            "create",
            "serve-bot",
            "--app",
            "com.apple.calculator",
            "--json",
            "--home",
            &home_str,
        ],
    );
    assert_eq!(
        created.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    let value: Value = serde_json::from_slice(&created.stdout).unwrap();
    let secret = value["token"].as_str().unwrap().to_string();
    let id = value["id"].as_str().unwrap().to_string();

    let handle = start(ServeOptions {
        home: Some(home.to_path_buf()),
        port: 0,
        helper_disabled: true,
        ..ServeOptions::default()
    })
    .expect("start serve");
    let addr = handle.info().addr;
    let auth = vec![("Authorization", format!("Bearer {secret}"))];

    // initialize succeeds for the per-client token.
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;
    let (status, body) = request(addr, "POST", "/mcp", &auth, Some(init));
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap()["result"]["serverInfo"]["name"],
        "goldendive"
    );
    assert!(!body.contains(&secret));

    // Non-MCP control routes reject per-client tokens with 403.
    for (method, path) in [
        ("GET", "/providers"),
        ("GET", "/agent/task"),
        ("GET", "/status"),
    ] {
        let (status, body) = request(addr, method, path, &auth, None);
        assert_eq!(status, 403, "{method} {path}: {body}");
        let value: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["error"]["code"], "token_scope_denied", "{path}");
    }
    let (status, _) = request(addr, "GET", "/health", &auth, None);
    assert_eq!(status, 200);

    // Ungranted app is denied before backend/helper dispatch.
    let (status, body) = rpc_call(
        addr,
        Some(&secret),
        "observe",
        json!({"app": "com.apple.Notes"}),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["result"]["isError"], true);
    assert_eq!(
        body["result"]["structuredContent"]["error_code"],
        "token_scope_denied"
    );

    // Granted app passes scope (then fails on the unimplemented backend).
    let (status, body) = rpc_call(
        addr,
        Some(&secret),
        "observe",
        json!({"app": "com.apple.calculator"}),
    );
    assert_eq!(status, 200);
    assert_eq!(body["result"]["isError"], true);
    assert_eq!(
        body["result"]["structuredContent"]["error"]["code"],
        "capability_unavailable"
    );

    // CLI grant hot-reloads into the running server.
    let grant = run_home(
        home,
        &[
            "token",
            "grant",
            &id,
            "com.apple.Notes",
            "--home",
            &home_str,
        ],
    );
    assert_eq!(grant.status.code(), Some(0));
    let (status, body) = rpc_call(
        addr,
        Some(&secret),
        "observe",
        json!({"app": "com.apple.Notes"}),
    );
    assert_eq!(status, 200);
    assert_eq!(
        body["result"]["structuredContent"]["error"]["code"],
        "capability_unavailable"
    );

    // No auth header with master unset remains open for local clients.
    let (status, body) = request(addr, "POST", "/mcp", &[], Some(init));
    assert_eq!(status, 200, "{body}");

    handle.shutdown().unwrap();
}
