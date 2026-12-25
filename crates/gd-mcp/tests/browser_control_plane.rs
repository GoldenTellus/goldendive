use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use gd_mcp::control_plane::{handle_control_request, ControlPlane};
use gd_mcp::{BrowserPolicy, BROWSERS_FILE};
use serde_json::{json, Value};

static NEXT: AtomicU64 = AtomicU64::new(1);

fn temp_policy(name: &str) -> (PathBuf, BrowserPolicy) {
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "gd-mcp-browsers-cp-{}-{id}-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let policy = BrowserPolicy::load(dir.join(BROWSERS_FILE));
    (dir, policy)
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

#[test]
fn browsers_route_reads_status_and_allows_app_writes_only() {
    let (dir, policy) = temp_policy("writes");
    let plane = ControlPlane::default().with_browsers(policy);
    assert!(plane.browser_policy().is_some());

    let (status, body) = send(&plane, "GET", "/browsers", None);
    assert_eq!(status, 200);
    assert_eq!(body["failClosed"], false);
    assert_eq!(body["configError"], Value::Null);
    assert_eq!(body["firstUseAck"], false);
    assert_eq!(body["firstUsePrompt"], true);
    assert_eq!(body["mcpBrowserControl"]["granted"], false);
    let browsers = body["browsers"].as_array().unwrap();
    assert_eq!(browsers.len(), 6);
    assert!(browsers
        .iter()
        .all(|browser| browser["enabled"].as_bool() == Some(true)));
    let chrome = browsers
        .iter()
        .find(|browser| browser["id"] == "chrome")
        .unwrap();
    assert_eq!(chrome["bundle"], "com.google.Chrome");
    assert_eq!(chrome["name"], "Google Chrome");

    let (status, body) = send(
        &plane,
        "POST",
        "/browsers",
        Some(json!({"action": "disable", "browser": "chrome"})),
    );
    assert_eq!(status, 200, "{body}");
    let chrome = body["browsers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|browser| browser["id"] == "chrome")
        .unwrap();
    assert_eq!(chrome["enabled"], false);

    let (status, body) = send(
        &plane,
        "POST",
        "/browsers",
        Some(json!({"action": "enable", "browser": "chrome"})),
    );
    assert_eq!(status, 200);
    let chrome = body["browsers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|browser| browser["id"] == "chrome")
        .unwrap();
    assert_eq!(chrome["enabled"], true);

    let (status, body) = send(&plane, "POST", "/browsers", Some(json!({"action": "ack"})));
    assert_eq!(status, 200);
    assert_eq!(body["firstUseAck"], true);
    assert_eq!(body["firstUsePrompt"], false);

    let (status, body) = send(
        &plane,
        "POST",
        "/browsers",
        Some(json!({"action": "grant-mcp"})),
    );
    assert_eq!(status, 200);
    assert_eq!(body["mcpBrowserControl"]["granted"], true);
    assert!(body["mcpBrowserControl"]["grantedAt"].as_str().is_some());

    let (status, body) = send(
        &plane,
        "POST",
        "/browsers",
        Some(json!({"action": "revoke-mcp-grant"})),
    );
    assert_eq!(status, 200);
    assert_eq!(body["mcpBrowserControl"]["granted"], false);

    // A non-App source spoof is refused and leaves the config untouched.
    let before = fs::read_to_string(dir.join(BROWSERS_FILE)).unwrap();
    let (status, body) = send(
        &plane,
        "POST",
        "/browsers",
        Some(json!({"source": "mcp", "action": "disable", "browser": "chrome"})),
    );
    assert_eq!(status, 403);
    assert_eq!(body["error"]["code"], "browser_policy_app_only");
    assert_eq!(fs::read_to_string(dir.join(BROWSERS_FILE)).unwrap(), before);

    // Validation errors.
    let (status, body) = send(
        &plane,
        "POST",
        "/browsers",
        Some(json!({"action": "disable", "browser": "firefox"})),
    );
    assert_eq!(status, 400);
    assert_eq!(body["error"]["code"], "invalid_args");
    let (status, body) = send(
        &plane,
        "POST",
        "/browsers",
        Some(json!({"action": "disable"})),
    );
    assert_eq!(status, 400);
    assert_eq!(body["error"]["code"], "invalid_args");
    let (status, body) = send(
        &plane,
        "POST",
        "/browsers",
        Some(json!({"action": "explode"})),
    );
    assert_eq!(status, 400);
    assert_eq!(body["error"]["code"], "invalid_args");
    let response = handle_control_request(
        &plane,
        "POST",
        "/browsers",
        &[("Content-Type".into(), "text/plain".into())],
        b"{}",
    );
    assert_eq!(response.status, 415);
    let response = handle_control_request(&plane, "POST", "/browsers", &json_headers(), b"[]");
    assert_eq!(response.status, 400);
    let response = handle_control_request(&plane, "PUT", "/browsers", &json_headers(), b"{}");
    assert_eq!(response.status, 405);
    assert_eq!(response.header("allow"), Some("GET, POST"));
    let (status, body) = send(&plane, "GET", "/browsers/extra", None);
    assert_eq!(status, 501);
    assert_eq!(body["error"]["code"], "not_implemented");

    // Corrupt config reads as fail-closed through the route.
    fs::write(dir.join(BROWSERS_FILE), "{bad").unwrap();
    let (status, body) = send(&plane, "GET", "/browsers", None);
    assert_eq!(status, 200);
    assert_eq!(body["failClosed"], true);
    assert_eq!(body["configErrorCode"], "browser_config_corrupt");
    assert!(body["browsers"]
        .as_array()
        .unwrap()
        .iter()
        .all(|browser| browser["enabled"].as_bool() == Some(false)));
    assert_eq!(body["mcpBrowserControl"]["granted"], false);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn browsers_route_without_policy_reports_unavailable() {
    let plane = ControlPlane::default();
    let (status, body) = send(&plane, "GET", "/browsers", None);
    assert_eq!(status, 503);
    assert_eq!(body["error"]["code"], "browsers_unavailable");
    let (status, body) = send(&plane, "POST", "/browsers", Some(json!({"action": "ack"})));
    assert_eq!(status, 503);
    assert_eq!(body["error"]["code"], "browsers_unavailable");
}
