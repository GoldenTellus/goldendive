#[path = "channel_http_support/mod.rs"]
mod common;
#[path = "support/mod.rs"]
mod support;

use common::*;
use gd_mcp::{ControlPlane, HttpPolicy, TokenStore};
use serde_json::json;

const GOOD: &str = "goldendive.channel.v1";

#[test]
fn channel_routes_reject_origin_and_enforce_auth_and_scope() {
    let running = Running::start(ControlPlane::default(), HttpPolicy::default());
    let addr = running.addr;
    for origin in ["http://localhost:3000", "http://evil.example", "null"] {
        let headers = [("Origin", origin), ("Content-Type", "application/json")];
        let (status, _, body, _) = request(
            addr,
            "POST",
            "/channel/attach",
            &headers,
            Some(&json!({"version": GOOD, "type": "claude-code"}).to_string()),
        );
        assert_eq!(status, 403, "{origin}: {body}");
        assert_eq!(body["error"]["code"], "origin_not_allowed", "{origin}");
        let (status, _, body, _) =
            request(addr, "GET", "/channel/tools", &[("Origin", origin)], None);
        assert_eq!(status, 403, "{origin}");
        assert_eq!(body["error"]["code"], "origin_not_allowed");
    }
    running.stop();

    // Bearer auth is required on all channel routes; 401 includes WWW-Authenticate.
    let master = "m".repeat(32);
    let policy = HttpPolicy::default().with_bearer_token(&master).unwrap();
    let running = Running::start(ControlPlane::default(), policy);
    let addr = running.addr;
    let body = json!({"version": GOOD, "type": "antigravity"});
    let (status, headers, _, _) = request(
        addr,
        "POST",
        "/channel/attach",
        &[("Content-Type", "application/json")],
        Some(&body.to_string()),
    );
    assert_eq!(status, 401);
    assert!(headers
        .iter()
        .any(|(name, value)| name == "www-authenticate" && value == "Bearer"));
    let auth = format!("Bearer {master}");
    let (status, attach, _) = json_request(
        addr,
        "POST",
        "/channel/attach",
        &body,
        &[("Authorization", &auth)],
    );
    assert_eq!(status, 200);
    assert_eq!(attach["channel"]["type"], "antigravity");
    let (status, _, _, _) = request(
        addr,
        "GET",
        "/channel/tools",
        &[("Authorization", &format!("Bearer {}", "w".repeat(32)))],
        None,
    );
    assert_eq!(status, 401);
    running.stop();

    // Per-client tokens are rejected on non-MCP control routes (403), including /channel.
    let dir = TempDir::new("tokens");
    let store = TokenStore::new(dir.0.join("tokens.json"));
    let created = store
        .create("channel-bot", &["com.apple.calculator".to_string()])
        .unwrap();
    let policy = HttpPolicy::default()
        .with_bearer_token(&master)
        .unwrap()
        .with_client_tokens(store);
    let running = Running::start(ControlPlane::default(), policy);
    let addr = running.addr;
    let client_auth = format!("Bearer {}", created.token);
    for (method, path, payload) in [
        ("GET", "/channel/tools", None),
        (
            "GET",
            "/channel/attach?version=goldendive.channel.v1&type=claude-code",
            None,
        ),
        (
            "POST",
            "/channel/attach",
            Some(json!({"version": GOOD, "type": "claude-code"}).to_string()),
        ),
        (
            "POST",
            "/channel/call",
            Some(json!({"version": GOOD, "name": "observe"}).to_string()),
        ),
    ] {
        let headers = if payload.is_some() {
            vec![
                ("Authorization", client_auth.as_str()),
                ("Content-Type", "application/json"),
                ("Accept", "text/event-stream"),
            ]
        } else {
            vec![
                ("Authorization", client_auth.as_str()),
                ("Accept", "text/event-stream"),
            ]
        };
        let (status, _, body, text) = request(addr, method, path, &headers, payload.as_deref());
        assert_eq!(status, 403, "{method} {path}: {text}");
        assert_eq!(
            body["error"]["code"], "token_scope_denied",
            "{method} {path}"
        );
        assert!(!text.contains(&created.token));
    }
    running.stop();
}
