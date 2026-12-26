use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use gd_config::{Config, ProviderConfigService};
use gd_mcp::control_plane::{handle_control_request, ControlPlane};
use serde_json::{json, Value};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "gd-provider-control-{}-{label}-{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn env_from(pairs: &[(&str, &str)]) -> gd_config::EnvLookup {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    Arc::new(move |name| map.get(name).cloned())
}

fn service(dir: &Path, pairs: &[(&str, &str)]) -> ProviderConfigService {
    ProviderConfigService::new(dir, env_from(pairs))
}

fn json_headers() -> Vec<(String, String)> {
    vec![("Content-Type".into(), "application/json".into())]
}

fn send(plane: &ControlPlane, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
    let bytes = body
        .map(|value| value.to_string().into_bytes())
        .unwrap_or_default();
    let headers = if bytes.is_empty() {
        Vec::new()
    } else {
        json_headers()
    };
    let response = handle_control_request(plane, method, path, &headers, &bytes);
    let value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
    (response.status, value)
}

fn post(plane: &ControlPlane, path: &str, body: Value) -> (u16, Value) {
    send(plane, "POST", path, Some(body))
}

fn read_request(stream: &mut std::net::TcpStream) -> String {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut content_length = 0usize;
    let mut header_end = None;
    loop {
        let read = stream.read(&mut chunk).unwrap_or(0);
        if read == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..read]);
        if header_end.is_none() {
            if let Some(pos) = buf.windows(4).position(|window| window == b"\r\n\r\n") {
                header_end = Some(pos);
                let head = String::from_utf8_lossy(&buf[..pos]);
                for line in head.lines() {
                    if let Some((name, value)) = line.split_once(':') {
                        if name.eq_ignore_ascii_case("content-length") {
                            content_length = value.trim().parse().unwrap_or(0);
                        }
                    }
                }
            }
        }
        if let Some(pos) = header_end {
            if buf.len() >= pos + 4 + content_length {
                break;
            }
        }
    }
    String::from_utf8_lossy(&buf).to_string()
}

fn spawn_provider_mock(
    status: &'static str,
    body: &'static str,
) -> (u16, thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let request = read_request(&mut stream);
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();
        request
    });
    (port, handle)
}

fn write_existing_config(dir: &Path, config: &Config) {
    std::fs::write(
        dir.join("config.json"),
        serde_json::to_string_pretty(config).unwrap(),
    )
    .unwrap();
}

#[test]
fn provider_set_use_remove_roundtrip_preserves_fields_and_never_exposes_keys() {
    let temp = TempDir::new("roundtrip");
    let service = service(&temp.0, &[("LOCAL_KEY", "sk-super-secret-value")]);
    let existing = Config {
        providers: vec![],
        provider: None,
        poll_ms: 500,
        traces: true,
        allowed_providers: vec!["local".into()],
        allowed_deciders: vec!["local".into()],
    };
    write_existing_config(&temp.0, &existing);
    let plane = ControlPlane::default().with_provider_service(service.clone());
    let clone = plane.clone();

    let (status, body) = post(
        &plane,
        "/providers/set",
        json!({
            "name": "local",
            "base_url": "https://api.example.test/v1",
            "model": "m1",
            "api_key_env": "LOCAL_KEY",
            "select": true
        }),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["count"], 1);
    assert_eq!(body["selected_provider"], "local");
    assert_eq!(body["providers"][0]["name"], "local");
    assert_eq!(body["providers"][0]["api_key_configured"], true);
    assert_eq!(body["providers"][0]["key_present"], true);
    assert_eq!(body["writable"], true);
    assert!(!body.to_string().contains("LOCAL_KEY"));
    assert!(!body.to_string().contains("sk-super-secret-value"));

    let (status, body) = send(&plane, "GET", "/providers", None);
    assert_eq!(status, 200);
    assert_eq!(body["count"], 1);
    assert_eq!(body["selected_provider"], "local");
    assert!(!body.to_string().contains("LOCAL_KEY"));
    assert!(!body.to_string().contains("sk-super-secret-value"));
    let (_, cloned_body) = send(&clone, "GET", "/providers", None);
    assert_eq!(cloned_body["count"], 1);

    let config_path = temp.0.join("config.json");
    let text = std::fs::read_to_string(&config_path).unwrap();
    assert!(text.contains("LOCAL_KEY"));
    assert!(!text.contains("sk-super-secret-value"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&config_path)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
    let saved = Config::from_file(&config_path).unwrap();
    assert_eq!(saved.poll_ms, 500);
    assert!(saved.traces);
    assert_eq!(saved.allowed_providers, vec!["local"]);
    assert_eq!(saved.allowed_deciders, vec!["local"]);
    assert_eq!(saved.provider.as_deref(), Some("local"));

    let (status, body) = post(
        &plane,
        "/providers/set",
        json!({
            "name": "anthropic",
            "base_url": "https://api.anthropic.com/v1",
            "model": "claude-test",
            "api_key_env": "ANTHROPIC_KEY"
        }),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["count"], 2);
    assert_eq!(body["selected_provider"], "local");

    let (status, body) = post(&plane, "/providers/use", json!({"name": "anthropic"}));
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["selected_provider"], "anthropic");

    let (status, body) = post(&plane, "/providers/remove", json!({"name": "local"}));
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["count"], 1);
    assert_eq!(body["providers"][0]["name"], "anthropic");

    let (status, body) = post(&plane, "/providers/remove", json!({"name": "anthropic"}));
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["count"], 0);
    assert!(body["selected_provider"].is_null());
}

#[test]
fn provider_routes_fail_closed_on_bad_input_secrets_missing_service_and_corrupt_config() {
    let temp = TempDir::new("errors");
    let provider_service = service(&temp.0, &[("MY_KEY", "sk-live-secret-value-123")]);
    let plane = ControlPlane::default().with_provider_service(provider_service);
    let (status, body) = post(
        &plane,
        "/providers/set",
        json!({
            "name": "p",
            "base_url": "https://api.example.test/v1",
            "model": "m",
            "api_key_env": "MY_KEY",
            "select": true
        }),
    );
    assert_eq!(status, 200, "{body}");
    let path = temp.0.join("config.json");
    let before = std::fs::read_to_string(&path).unwrap();

    let response = handle_control_request(&plane, "POST", "/providers/set", &[], b"{}");
    assert_eq!(response.status, 415);
    let response = handle_control_request(
        &plane,
        "POST",
        "/providers/set",
        &[("Content-Type".into(), "application/json".into())],
        b"{not json",
    );
    assert_eq!(response.status, 400);

    let (status, body) = post(
        &plane,
        "/providers/set",
        json!({"name": "p", "base_url": "https://a.test", "model": "m", "raw_key": "sk-live-secret-value-123"}),
    );
    assert_eq!(status, 400);
    assert_eq!(body["error"]["code"], "invalid_args");
    assert!(!body.to_string().contains("sk-live-secret-value-123"));

    let (status, body) = post(
        &plane,
        "/providers/set",
        json!({"name": "p", "base_url": "https://a.test", "model": "m", "api_key_env": "sk-live-secret-value-123"}),
    );
    assert_eq!(status, 400);
    assert_eq!(body["error"]["code"], "invalid_api_key_env");
    assert!(!body.to_string().contains("sk-live-secret-value-123"));

    let (status, body) = post(
        &plane,
        "/providers/set",
        json!({"name": "p", "base_url": "https://a.test", "model": "sk-live-secret-value-123", "api_key_env": "MY_KEY"}),
    );
    assert_eq!(status, 400);
    assert_eq!(body["error"]["code"], "secret_value_rejected");
    assert!(!body.to_string().contains("sk-live-secret-value-123"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);

    let (status, body) = post(&plane, "/providers/use", json!({"name": "absent"}));
    assert_eq!(status, 404);
    assert_eq!(body["error"]["code"], "provider_not_found");
    let (status, body) = post(&plane, "/providers/remove", json!({"name": "absent"}));
    assert_eq!(status, 404);
    assert_eq!(body["error"]["code"], "provider_not_found");
    let (status, body) = post(&plane, "/providers/use", json!({}));
    assert_eq!(status, 400);
    assert_eq!(body["error"]["code"], "invalid_args");
    let (status, _body) = post(&plane, "/providers/set", json!({"name": "p"}));
    assert_eq!(status, 400);

    let unwired = ControlPlane::default();
    let (status, body) = post(
        &unwired,
        "/providers/set",
        json!({"name": "p", "base_url": "https://a.test", "model": "m"}),
    );
    assert_eq!(status, 503);
    assert_eq!(body["error"]["code"], "provider_config_unavailable");
    let (status, _) = post(&unwired, "/providers/test", json!({}));
    assert_eq!(status, 503);
    let response =
        handle_control_request(&unwired, "POST", "/providers/set", &json_headers(), b"{}");
    assert_eq!(response.status, 503);

    // Corrupt existing config fails closed on mutation and on read view.
    let corrupt = TempDir::new("corrupt");
    std::fs::write(corrupt.0.join("config.json"), "{not json").unwrap();
    let plane = ControlPlane::default().with_provider_service(service(&corrupt.0, &[]));
    let (status, body) = post(&plane, "/providers/use", json!({"name": "p"}));
    assert_eq!(status, 400);
    assert_eq!(body["error"]["code"], "config_invalid");
    let (status, body) = send(&plane, "GET", "/providers", None);
    assert_eq!(status, 200);
    assert_eq!(body["state"], "invalid");
    assert!(body["error"].is_string());
}

#[test]
fn provider_test_uses_real_provider_client_against_loopback_mock() {
    let temp = TempDir::new("test-ok");
    let response_body =
        r#"{"choices":[{"message":{"role":"assistant","content":"hello from mock"}}]}"#;
    let response_body: &'static str = Box::leak(response_body.to_string().into_boxed_str());
    let (port, server) = spawn_provider_mock("200 OK", response_body);
    let config = Config {
        providers: vec![gd_config::ProviderConfig {
            name: "local".into(),
            base_url: format!("http://127.0.0.1:{port}/v1"),
            model: "mock-model".into(),
            api_key_env: Some("TEST_KEY".into()),
            convention: String::new(),
            stream: true,
            live: false,
        }],
        provider: Some("local".into()),
        ..Config::default()
    };
    write_existing_config(&temp.0, &config);
    let plane = ControlPlane::default()
        .with_provider_service(service(&temp.0, &[("TEST_KEY", "sk-test-secret-key")]))
        .with_provider_test_loopback();
    let (status, body) = post(&plane, "/providers/test", json!({}));
    let request = server.join().unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["ok"], true);
    assert_eq!(body["tested"], true);
    assert_eq!(body["provider"], "local");
    assert_eq!(body["model"], "mock-model");
    assert_eq!(body["reply"], "hello from mock");
    assert!(!body.to_string().contains("sk-test-secret-key"));
    assert!(request.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"));
    let lower = request.to_ascii_lowercase();
    assert!(lower.contains("authorization: bearer sk-test-secret-key"));
    assert!(lower.contains("content-type: application/json"));
    assert!(request.contains("\"max_tokens\":1"), "{request}");
    assert!(!body.to_string().contains("Reply with OK"));

    let (status, body) = post(&plane, "/providers/test", json!({"provider": "local"}));
    // Server only accepted one connection; this call must fail closed, not hang.
    assert_eq!(status, 502, "{body}");
    assert_eq!(body["error"]["code"], "provider_test_failed");
    assert!(!body.to_string().contains("sk-test-secret-key"));

    let (status, body) = post(&plane, "/providers/test", json!({"provider": "missing"}));
    assert_eq!(status, 404);
    assert_eq!(body["error"]["code"], "provider_not_found");

    let response = handle_control_request(&plane, "GET", "/providers/test", &json_headers(), b"{}");
    assert_eq!(response.status, 405);
    assert_eq!(response.header("allow"), Some("POST"));
}

#[test]
fn provider_test_reports_missing_key_upstream_error_and_egress_denial_sanitized() {
    let temp = TempDir::new("test-errors");
    let error_body: &'static str = r#"{"error":{"message":"upstream failed"}}"#;
    let (port, server) = spawn_provider_mock("500 Internal Server Error", error_body);
    let mut config = Config {
        providers: vec![gd_config::ProviderConfig {
            name: "local".into(),
            base_url: format!("http://127.0.0.1:{port}/v1"),
            model: "mock-model".into(),
            api_key_env: Some("TEST_KEY".into()),
            convention: String::new(),
            stream: true,
            live: false,
        }],
        provider: Some("local".into()),
        ..Config::default()
    };
    write_existing_config(&temp.0, &config);
    let with_key = ControlPlane::default()
        .with_provider_service(service(&temp.0, &[("TEST_KEY", "sk-test-secret-key")]))
        .with_provider_test_loopback();
    let (status, body) = post(&with_key, "/providers/test", json!({}));
    let _ = server.join().unwrap();
    assert_eq!(status, 502, "{body}");
    assert_eq!(body["error"]["code"], "provider_test_failed");
    assert!(!body.to_string().contains("sk-test-secret-key"));

    let no_key = ControlPlane::default().with_provider_service(service(&temp.0, &[]));
    let (status, body) = post(&no_key, "/providers/test", json!({}));
    assert_eq!(status, 503, "{body}");
    assert_eq!(body["error"]["code"], "provider_key_missing");
    assert!(body["error"]["message"]
        .as_str()
        .unwrap()
        .contains("TEST_KEY"));
    assert!(!body.to_string().contains("sk-test-secret-key"));

    // Two providers with no default requires explicit selection.
    config.providers.push(gd_config::ProviderConfig {
        name: "second".into(),
        base_url: "https://api.example.test/v1".into(),
        model: "m2".into(),
        api_key_env: None,
        convention: String::new(),
        stream: true,
        live: false,
    });
    config.provider = None;
    write_existing_config(&temp.0, &config);
    let plane = ControlPlane::default().with_provider_service(service(&temp.0, &[]));
    let (status, body) = post(&plane, "/providers/test", json!({}));
    assert_eq!(status, 400);
    assert_eq!(body["error"]["code"], "invalid_args");

    // Plaintext non-loopback HTTP is denied by egress policy before any network call.
    let egress_dir = TempDir::new("egress");
    let egress_config = Config {
        providers: vec![gd_config::ProviderConfig {
            name: "local".into(),
            base_url: "http://plain.example.test/v1".into(),
            model: "m".into(),
            api_key_env: Some("TEST_KEY".into()),
            convention: String::new(),
            stream: true,
            live: false,
        }],
        provider: Some("local".into()),
        ..Config::default()
    };
    write_existing_config(&egress_dir.0, &egress_config);
    let plane = ControlPlane::default()
        .with_provider_service(service(&egress_dir.0, &[("TEST_KEY", "sk-egress-secret")]));
    let (status, body) = post(&plane, "/providers/test", json!({}));
    assert_eq!(status, 502, "{body}");
    assert_eq!(body["error"]["code"], "provider_test_failed");
    assert!(!body.to_string().contains("sk-egress-secret"));

    let missing = TempDir::new("no-config");
    let plane = ControlPlane::default().with_provider_service(service(&missing.0, &[]));
    let (status, body) = post(&plane, "/providers/test", json!({}));
    assert_eq!(status, 503, "{body}");
    assert_eq!(body["error"]["code"], "provider_not_configured");
}
