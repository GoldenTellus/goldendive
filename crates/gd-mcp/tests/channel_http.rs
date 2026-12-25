#[path = "channel_http_support/mod.rs"]
mod common;
#[path = "support/mod.rs"]
mod support;

use common::*;
use gd_mcp::{ControlPlane, HttpPolicy};
use serde_json::json;

const GOOD: &str = "goldendive.channel.v1";

#[test]
fn channel_routes_attach_tools_call_and_validation() {
    let running = Running::start(ControlPlane::default(), HttpPolicy::default());
    let addr = running.addr;

    // POST /channel/attach returns a handle + versioned status.
    let (status, attach, text) = json_request(
        addr,
        "POST",
        "/channel/attach",
        &json!({"version": GOOD, "type": "claude-code", "client": "claude/1.0", "bridge_id": "b-1"}),
        &[],
    );
    assert_eq!(status, 200, "{text}");
    assert_eq!(attach["protocol"], GOOD);
    assert_eq!(attach["backend"], "queue");
    assert_eq!(attach["channel"]["type"], "claude-code");
    assert_eq!(attach["channel"]["state"], "attached");
    assert_eq!(attach["channel"]["standby"], false);
    let channel_id = attach["channel_id"].as_str().unwrap().to_string();
    let handle = attach["handle"].as_str().unwrap().to_string();
    assert!(handle.starts_with("chh_"));
    assert!(!text.contains("secret"));
    assert!(attach.get("handle").is_some());

    // GET /channel/tools lists the delegate catalog.
    let (status, _, tools, _) = request(addr, "GET", "/channel/tools", &[], None);
    assert_eq!(status, 200);
    assert_eq!(tools["protocol"], GOOD);
    assert_eq!(tools["count"], 17);
    assert!(tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .any(|tool| tool["name"] == "act" && tool["mutating"] == true));
    let (status, _, tools, _) = request(addr, "GET", "/channel/tools?version=old", &[], None);
    assert_eq!(status, 400);
    assert_eq!(tools["error"]["code"], "channel_version_mismatch");
    let (status, _, _, _) = request(addr, "GET", "/channel/tools?x=1", &[], None);
    assert_eq!(status, 400);

    // POST /channel/call queues when no backend is wired (bounded queue).
    let call_body = json!({
        "version": GOOD,
        "channel_id": channel_id,
        "handle": handle,
        "name": "observe",
        "arguments": {"app": "Calculator", "secret": "do-not-echo"},
        "run_id": "run-1"
    });
    let (status, queued, text) = json_request(addr, "POST", "/channel/call", &call_body, &[]);
    assert_eq!(status, 202, "{text}");
    assert_eq!(queued["status"], "queued");
    assert_eq!(queued["queue_len"], 1);
    assert!(!text.contains("do-not-echo"));

    // Unknown channel / wrong handle fail closed.
    let wrong_handle = json!({
        "version": GOOD, "channel_id": "ch-1", "handle": "wrong", "name": "observe", "arguments": {}
    });
    let (status, body, _) = json_request(addr, "POST", "/channel/call", &wrong_handle, &[]);
    assert_eq!(
        (status, body["error"]["code"].as_str().unwrap()),
        (403, "invalid_channel_handle")
    );
    let unknown = json!({
        "version": GOOD, "channel_id": "ch-999", "handle": handle, "name": "observe", "arguments": {}
    });
    let (status, body, _) = json_request(addr, "POST", "/channel/call", &unknown, &[]);
    assert_eq!(
        (status, body["error"]["code"].as_str().unwrap()),
        (404, "unknown_channel")
    );

    // Attach/type/version/argument validation.
    for (body, status_expected, code) in [
        (json!({"type": "claude-code"}), 400, "invalid_args"),
        (
            json!({"version": "v0", "type": "claude-code"}),
            400,
            "channel_version_mismatch",
        ),
        (
            json!({"version": GOOD, "type": "opencode"}),
            400,
            "unknown_channel_type",
        ),
        (
            json!({"version": GOOD, "type": "claude-code", "x": 1}),
            400,
            "invalid_args",
        ),
    ] {
        let (status, body, _) = json_request(addr, "POST", "/channel/attach", &body, &[]);
        assert_eq!(status, status_expected, "{body}");
        assert_eq!(body["error"]["code"], code);
    }
    for (body, code) in [
        (json!({"version": GOOD, "name": "bogus"}), "invalid_args"),
        (
            json!({"version": "bad", "name": "observe"}),
            "channel_version_mismatch",
        ),
        (
            json!({"version": GOOD, "name": "observe", "arguments": []}),
            "invalid_args",
        ),
    ] {
        let (status, body, _) = json_request(addr, "POST", "/channel/call", &body, &[]);
        assert_eq!(status, 400, "{body}");
        assert_eq!(body["error"]["code"], code);
    }

    // Non-JSON, non-object and malformed bodies are rejected.
    let (status, _, _, _) = request(
        addr,
        "POST",
        "/channel/attach",
        &[("Content-Type", "text/plain")],
        Some("{}"),
    );
    assert_eq!(status, 415);
    let (status, _, _, _) = request(addr, "POST", "/channel/attach", &[], Some("{}"));
    assert_eq!(status, 415);
    let (status, _, _, _) = request(
        addr,
        "POST",
        "/channel/call",
        &[("Content-Type", "application/json")],
        Some("{not json"),
    );
    assert_eq!(status, 400);
    let (status, _, _, _) = request(
        addr,
        "POST",
        "/channel/attach",
        &[("Content-Type", "application/json")],
        Some("[]"),
    );
    assert_eq!(status, 400);

    // Methods and unimplemented channel sub-routes.
    for (method, path, allow) in [
        ("GET", "/channel/call", "POST"),
        ("DELETE", "/channel/attach", "GET, POST"),
        ("POST", "/channel/tools", "GET"),
    ] {
        let (status, headers, _, _) = request(addr, method, path, &[], None);
        assert_eq!(status, 405, "{method} {path}");
        assert!(headers
            .iter()
            .any(|(name, value)| name == "allow" && value == allow));
    }
    let (status, _, body, _) = request(addr, "GET", "/channel/unknown", &[], None);
    assert_eq!(
        (status, body["error"]["code"].as_str().unwrap()),
        (501, "not_implemented")
    );
    let (status, _, body, _) = request(
        addr,
        "GET",
        "/channel/attach",
        &[("Accept", "application/json")],
        None,
    );
    assert_eq!(
        (status, body["error"]["code"].as_str().unwrap()),
        (406, "sse_required")
    );

    running.stop();
}
