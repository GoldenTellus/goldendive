use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::thread;
use std::time::Duration;

use super::catalog::presets;
use super::{
    probe_health, ConnectedAgentsService, DEFAULT_MCP_URL, DEFAULT_PORT, MAX_HEALTH_REPLY_BYTES,
};

fn spawn_server(
    response: &'static str,
    delay: Duration,
) -> (SocketAddr, thread::JoinHandle<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut buf = [0u8; 512];
        while !request.windows(4).any(|window| window == b"\r\n\r\n") {
            let read = stream.read(&mut buf).unwrap_or(0);
            if read == 0 {
                break;
            }
            request.extend_from_slice(&buf[..read]);
        }
        if !delay.is_zero() {
            thread::sleep(delay);
        }
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();
        let _ = stream.shutdown(std::net::Shutdown::Both);
        request
    });
    (addr, handle)
}

fn http_ok(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[test]
fn catalog_has_exact_upstream_twelve_in_order() {
    let presets = presets();
    let ids: Vec<&str> = presets.iter().map(|preset| preset.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "deepseek-harness",
            "workbuddy",
            "doubao",
            "cindy",
            "claude-code",
            "codex",
            "opencode",
            "oh-my-pi",
            "hermes-agent",
            "openclaw",
            "orca",
            "grok-bot",
        ]
    );
    assert_eq!(presets.len(), 12);
    assert!(!ids.contains(&"cursor"));
    for preset in &presets {
        assert!(preset.endpoint.starts_with(DEFAULT_MCP_URL));
        assert_eq!(
            preset.endpoint,
            format!("{DEFAULT_MCP_URL}?client={}", preset.id)
        );
        assert!(!preset.prompt.is_empty());
        assert!(!preset.paste_hint.is_empty());
        assert!(!preset.hand_steps.is_empty());
    }
}

#[test]
fn catalog_preserves_paths_commands_aliases_and_upstream_verification() {
    let presets = presets();
    let by_id = |id: &str| presets.iter().find(|preset| preset.id == id).unwrap();

    assert_eq!(
        by_id("deepseek-harness").config_path.as_deref(),
        Some("~/.dsh/cordis.patch.yml")
    );
    assert_eq!(by_id("deepseek-harness").aliases, vec!["dsh-mcp-client"]);
    assert_eq!(
        by_id("workbuddy").config_path.as_deref(),
        Some("~/.workbuddy-ai/mcp.json")
    );
    assert_eq!(
        by_id("workbuddy").bundle_id.as_deref(),
        Some("com.workbuddy.workbuddy-ai")
    );
    assert_eq!(
        by_id("doubao").bundle_id.as_deref(),
        Some("com.bot.pc.doubao")
    );
    assert_eq!(by_id("cindy").bundle_id.as_deref(), Some("com.xd.cindy"));
    assert!(by_id("claude-code")
        .snippet
        .as_deref()
        .unwrap()
        .starts_with("claude mcp add --scope user --transport http goldendive "));
    assert!(by_id("codex")
        .snippet
        .as_deref()
        .unwrap()
        .starts_with("codex mcp add goldendive --url "));
    assert_eq!(
        by_id("opencode").config_path.as_deref(),
        Some("~/.config/opencode/opencode.json")
    );
    assert!(by_id("opencode")
        .snippet
        .as_deref()
        .unwrap()
        .contains("\"mcp\""));
    assert_eq!(
        by_id("oh-my-pi").config_path.as_deref(),
        Some("~/.omp/agent/mcp.json")
    );
    assert_eq!(by_id("oh-my-pi").aliases, vec!["omp-coding-agent"]);
    assert_eq!(
        by_id("hermes-agent").config_path.as_deref(),
        Some("~/.hermes/config.yaml")
    );
    assert_eq!(by_id("hermes-agent").aliases, vec!["hermes"]);
    assert!(by_id("openclaw")
        .snippet
        .as_deref()
        .unwrap()
        .contains("openclaw mcp probe goldendive"));
    assert!(!by_id("orca").detects);
    assert!(!by_id("grok-bot").detects);
    assert!(by_id("grok-bot").snippet.is_none());

    let verified: Vec<&str> = presets
        .iter()
        .filter(|preset| preset.verified_upstream)
        .map(|preset| preset.id.as_str())
        .collect();
    assert_eq!(verified.len(), 10);
    assert!(!verified.contains(&"claude-code"));
    assert!(!verified.contains(&"codex"));
    for preset in &presets {
        assert_eq!(preset.verified_upstream, preset.guide.is_some());
    }
}

#[test]
fn probe_ok_parses_health_without_authorization_header() {
    let body = r#"{"status":"ok","server":"goldendive-mcp","version":"1.0.0","sessions":3}"#;
    let response: &'static str = Box::leak(http_ok(body).into_boxed_str());
    let (addr, handle) = spawn_server(response, Duration::ZERO);
    let probe = probe_health(addr, Duration::from_millis(750));
    let request = String::from_utf8(handle.join().unwrap()).unwrap();
    assert!(request.starts_with("GET /health HTTP/1.1\r\n"));
    assert!(request.contains("Connection: close"));
    assert!(!request.to_ascii_lowercase().contains("authorization"));
    assert_eq!(probe.state, "ok");
    assert!(probe.available);
    assert!(probe.live_probe);
    assert!(!probe.simulated);
    assert_eq!(probe.code, "ok");
    assert_eq!(probe.status.as_deref(), Some("ok"));
    assert_eq!(probe.server.as_deref(), Some("goldendive-mcp"));
    assert_eq!(probe.version.as_deref(), Some("1.0.0"));
    assert_eq!(probe.sessions, Some(3));
    assert_eq!(probe.port, addr.port());
}

#[test]
fn probe_maps_unauthorized_http_error_malformed_and_missing_status() {
    let unauthorized: &'static str = "HTTP/1.1 401 Unauthorized\r\nContent-Length: 17\r\nConnection: close\r\n\r\n{\"error\":\"secret\"}";
    let (addr, handle) = spawn_server(unauthorized, Duration::ZERO);
    let probe = probe_health(addr, Duration::from_millis(750));
    let _ = handle.join().unwrap();
    assert_eq!(probe.state, "unauthorized");
    assert!(!probe.available);
    assert!(!probe.detail.contains("secret"));

    let server_error: &'static str =
        "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    let (addr, handle) = spawn_server(server_error, Duration::ZERO);
    let probe = probe_health(addr, Duration::from_millis(750));
    let _ = handle.join().unwrap();
    assert_eq!(probe.state, "http_error");
    assert_eq!(probe.code, "http_error");

    let bad_json: &'static str =
        "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nnotjs";
    let (addr, handle) = spawn_server(bad_json, Duration::ZERO);
    let probe = probe_health(addr, Duration::from_millis(750));
    let _ = handle.join().unwrap();
    assert_eq!(probe.state, "malformed");
    assert_eq!(probe.code, "malformed_reply");

    let missing_status: &'static str =
        "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
    let (addr, handle) = spawn_server(missing_status, Duration::ZERO);
    let probe = probe_health(addr, Duration::from_millis(750));
    let _ = handle.join().unwrap();
    assert_eq!(probe.state, "malformed");
}

#[test]
fn probe_reports_unreachable_timeout_non_loopback_and_size_bound() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    let unreachable = probe_health(addr, Duration::from_millis(100));
    assert_eq!(unreachable.state, "unreachable");
    assert!(!unreachable.available);

    let slow: &'static str = http_ok("{\"status\":\"ok\"}").leak();
    let (addr, handle) = spawn_server(slow, Duration::from_millis(500));
    let timed_out = probe_health(addr, Duration::from_millis(60));
    assert_eq!(timed_out.state, "timeout");
    assert_eq!(timed_out.code, "timeout");
    let _ = handle.join();

    let remote: SocketAddr = "192.0.2.1:18790".parse().unwrap();
    let rejected = probe_health(remote, Duration::from_millis(60));
    assert_eq!(rejected.state, "unavailable");
    assert_eq!(rejected.code, "non_loopback_target");
    assert!(!rejected.live_probe);

    let huge_body = "x".repeat(MAX_HEALTH_REPLY_BYTES + 64);
    let huge: &'static str = Box::leak(http_ok(&huge_body).into_boxed_str());
    let (addr, handle) = spawn_server(huge, Duration::ZERO);
    let oversized = probe_health(addr, Duration::from_millis(750));
    let _ = handle.join();
    assert_eq!(oversized.state, "malformed");
    assert_eq!(oversized.code, "reply_too_large");
}

#[test]
fn view_reports_honest_empty_usage_and_presets() {
    let body = r#"{"status":"ok","sessions":0}"#;
    let response: &'static str = Box::leak(http_ok(body).into_boxed_str());
    let (addr, handle) = spawn_server(response, Duration::ZERO);
    let service = ConnectedAgentsService::with_addr(addr, Duration::from_millis(750));
    let view = service.view();
    let _ = handle.join().unwrap();
    assert_eq!(view.endpoint, DEFAULT_MCP_URL);
    assert_eq!(view.port, addr.port());
    assert_eq!(view.presets.len(), 12);
    assert!(view.usage.is_empty());
    assert!(!view.usage_tracked);
    assert!(view.note.contains("No usage log is configured"));
    assert!(view.usage_error.is_none());
    assert_eq!(view.service.state, "ok");
    let json = serde_json::to_string(&view).unwrap();
    assert!(json.contains("\"usageTracked\":false"));
    assert!(json.contains("\"liveProbe\":true"));
    assert!(json.contains("\"verifiedUpstream\":true"));
}

#[test]
fn tracked_usage_log_is_read_and_missing_log_is_empty() {
    let body = r#"{"status":"ok","sessions":0}"#;
    let response: &'static str = Box::leak(http_ok(body).into_boxed_str());
    let (addr, handle) = spawn_server(response, Duration::ZERO);
    let missing = std::env::temp_dir().join(format!(
        "gd-connected-usage-missing-{}.jsonl",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&missing);
    let service = ConnectedAgentsService::with_addr(addr, Duration::from_millis(750))
        .with_usage_log(&missing);
    let view = service.view();
    let _ = handle.join().unwrap();
    assert!(view.usage_tracked);
    assert!(view.usage.is_empty());
    assert!(view.usage_error.is_none());
    assert!(view.note.contains("mcp-clients.jsonl"));

    let path = std::env::temp_dir().join(format!(
        "gd-connected-usage-view-{}.jsonl",
        std::process::id()
    ));
    std::fs::write(
        &path,
        "{\"ts\":1700000000,\"client\":\"workbuddy\",\"op\":\"initialize\",\"ok\":true}\n\
         {\"ts\":1700000010,\"client\":\"workbuddy\",\"op\":\"tools/call:observe\",\"ok\":false}\n",
    )
    .unwrap();
    let body2: &'static str = Box::leak(http_ok(body).into_boxed_str());
    let (addr2, handle2) = spawn_server(body2, Duration::ZERO);
    let service2 = ConnectedAgentsService::with_addr(addr2, Duration::from_millis(750))
        .with_usage_log(&path);
    let view2 = service2.view();
    let _ = handle2.join().unwrap();
    assert!(view2.usage_tracked);
    assert_eq!(view2.usage.len(), 1);
    assert_eq!(view2.usage[0].client, "workbuddy");
    assert_eq!(view2.usage[0].calls, 2);
    assert_eq!(view2.usage[0].failures, 1);
    assert_eq!(view2.usage[0].last_seen, 1700000010);
    let json = serde_json::to_string(&view2).unwrap();
    assert!(json.contains("\"usageTracked\":true"));
    assert!(json.contains("\"lastSeen\":1700000010"));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn default_service_targets_loopback_port() {
    let service = ConnectedAgentsService::from_environment();
    let view = service.view();
    assert_eq!(view.port, DEFAULT_PORT);
    assert_eq!(view.endpoint, DEFAULT_MCP_URL);
    assert!(view.service.host == "127.0.0.1");
    assert!(view.service.port == DEFAULT_PORT);
}
