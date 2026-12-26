use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use gd_live::memory::{MemorySettingsService, SqliteMemoryStore, MEMORY_DB_FILE};
use gd_mcp::control_plane::{handle_control_request, ControlPlane};
use serde_json::{json, Value};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "gd-memory-control-{}-{label}-{id}",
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

    fn db(&self) -> PathBuf {
        self.0.join(MEMORY_DB_FILE)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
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

#[test]
fn memory_routes_unwired_and_wrong_methods_report_honestly() {
    let plane = ControlPlane::default();
    let (status, body) = send(&plane, "GET", "/agent/memory", None);
    assert_eq!(status, 503);
    assert_eq!(body["error"]["code"], "memory_service_unavailable");
    let (status, body) = post(&plane, "/agent/memory/gc", json!({}));
    assert_eq!(status, 503);
    assert_eq!(body["error"]["code"], "memory_service_unavailable");
    let (status, body) = post(&plane, "/agent/memory/clear", json!({"confirm": true}));
    assert_eq!(status, 503);
    assert_eq!(body["error"]["code"], "memory_service_unavailable");

    let response = handle_control_request(&plane, "POST", "/agent/memory", &json_headers(), b"{}");
    assert_eq!(response.status, 405);
    assert_eq!(response.header("allow"), Some("GET"));
    for path in ["/agent/memory/gc", "/agent/memory/clear"] {
        let response = handle_control_request(&plane, "GET", path, &json_headers(), b"{}");
        assert_eq!(response.status, 405, "{path}");
        assert_eq!(response.header("allow"), Some("POST"), "{path}");
    }
}

#[test]
fn memory_get_gc_and_confirmed_clear_use_real_sqlite_store() {
    let temp = TempDir::new("roundtrip");
    let service = MemorySettingsService::with_path(temp.db());
    let plane = ControlPlane::default().with_memory_service(service);

    let (status, view) = send(&plane, "GET", "/agent/memory", None);
    assert_eq!(status, 200);
    assert_eq!(view["state"], "missing");
    assert_eq!(view["exists"], false);
    assert_eq!(view["totalRows"], 0);
    assert_eq!(view["ttlDays"], 7);
    assert_eq!(view["maxBytes"], 256 * 1024 * 1024);
    assert!(!temp.db().exists(), "read-only view must not create the DB");

    {
        let store = SqliteMemoryStore::open(temp.db()).unwrap();
        store.put_task("task-1", "one", "done", None).unwrap();
        store.put_task("task-2", "two", "running", None).unwrap();
    }
    let (status, view) = send(&plane, "GET", "/agent/memory", None);
    assert_eq!(status, 200);
    assert_eq!(view["state"], "ok");
    assert_eq!(view["exists"], true);
    assert_eq!(view["totalRows"], 2);
    let tasks = view["tables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|table| table["name"] == "tasks")
        .unwrap();
    assert_eq!(tasks["rows"], 2);

    let (status, gc) = post(&plane, "/agent/memory/gc", json!({}));
    assert_eq!(status, 200, "{gc}");
    assert_eq!(gc["view"]["state"], "ok");
    assert!(gc["total"].is_u64());
    assert_eq!(gc["view"]["totalRows"], 2);

    let (status, body) = post(&plane, "/agent/memory/clear", json!({}));
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["error"]["code"], "confirmation_required");
    let (status, body) = post(&plane, "/agent/memory/clear", json!({"confirm": false}));
    assert_eq!(status, 400);
    assert_eq!(body["error"]["code"], "confirmation_required");
    let (_, after_refusal) = send(&plane, "GET", "/agent/memory", None);
    assert_eq!(after_refusal["totalRows"], 2);

    let (status, cleared) = post(&plane, "/agent/memory/clear", json!({"confirm": true}));
    assert_eq!(status, 200, "{cleared}");
    assert_eq!(cleared["tasks"], 2);
    assert_eq!(cleared["total"], 2);
    assert_eq!(cleared["view"]["totalRows"], 0);
    let (_, after) = send(&plane, "GET", "/agent/memory", None);
    assert_eq!(after["totalRows"], 0);
}

#[test]
fn memory_routes_reject_bad_bodies_and_report_symlink_db_insecure() {
    let temp = TempDir::new("errors");
    let plane =
        ControlPlane::default().with_memory_service(MemorySettingsService::with_path(temp.db()));

    let response = handle_control_request(&plane, "POST", "/agent/memory/gc", &[], b"{}");
    assert_eq!(response.status, 415);
    let response =
        handle_control_request(&plane, "POST", "/agent/memory/gc", &json_headers(), b"{");
    assert_eq!(response.status, 400);

    let (status, body) = post(&plane, "/agent/memory/gc", json!({"unexpected": true}));
    assert_eq!(status, 400);
    assert_eq!(body["error"]["code"], "invalid_args");
    let (status, body) = post(&plane, "/agent/memory/clear", json!({"confirm": "yes"}));
    assert_eq!(status, 400);
    assert_eq!(body["error"]["code"], "invalid_args");
    let (status, body) = post(
        &plane,
        "/agent/memory/clear",
        json!({"confirm": true, "x": 1}),
    );
    assert_eq!(status, 400);
    assert_eq!(body["error"]["code"], "invalid_args");

    #[cfg(unix)]
    {
        let symlink_root = TempDir::new("symlink");
        let real = symlink_root.0.join("real.sqlite");
        std::fs::write(&real, b"").unwrap();
        std::os::unix::fs::symlink(&real, symlink_root.db()).unwrap();
        let plane = ControlPlane::default()
            .with_memory_service(MemorySettingsService::with_path(symlink_root.db()));
        let (status, view) = send(&plane, "GET", "/agent/memory", None);
        assert_eq!(status, 200);
        assert_eq!(view["state"], "invalid");
        assert!(view["error"].as_str().unwrap().contains("symlink"));
        let (status, body) = post(&plane, "/agent/memory/clear", json!({"confirm": true}));
        assert_eq!(status, 400);
        assert_eq!(body["error"]["code"], "insecure_memory_db");
    }

    let wrong = TempDir::new("wrong-method");
    let _ = wrong;
    let plane = ControlPlane::default().with_memory_service(MemorySettingsService::without_path());
    let (status, body) = post(&plane, "/agent/memory/gc", json!({}));
    assert_eq!(status, 503);
    assert_eq!(body["error"]["code"], "memory_settings_unavailable");
}
