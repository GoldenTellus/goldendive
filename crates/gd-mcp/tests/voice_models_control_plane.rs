use std::sync::{Arc, Mutex};

use gd_mcp::control_plane::{handle_control_request, ControlPlane};
use gd_mcp::voice_models::{default_registry, VOICE_MODELS_CANCEL_PATH, VOICE_MODELS_PATH};
use gd_stt::{ModelPermission, ModelRegistry};
use serde_json::{json, Value};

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

fn with_registry(registry: ModelRegistry) -> ControlPlane {
    ControlPlane::default().with_voice_models(Arc::new(Mutex::new(registry)))
}

#[test]
fn voice_models_default_list_and_methods_are_truthful() {
    let plane = ControlPlane::default();
    let (status, body) = send(&plane, "GET", "/voice/models", None);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["count"], 3);
    assert_eq!(body["downloaderReady"], false);
    assert_eq!(body["runtimeReady"], false);
    assert!(body["note"]
        .as_str()
        .unwrap()
        .contains("downloader/host loader is not wired"));
    assert!(body["active"]["stt"].is_null());
    assert!(body["active"]["tts"].is_null());
    let ids: Vec<&str> = body["models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|model| model["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["sensevoice", "qwen3-asr", "whisper"]);
    for model in body["models"].as_array().unwrap() {
        assert_eq!(model["kind"], "stt");
        assert_eq!(model["state"], "not_installed");
        assert_eq!(model["installed"], false);
        assert_eq!(model["loaded"], false);
        assert_eq!(model["active"], false);
        assert!(model["lastError"].is_null());
    }

    for (method, path, allow) in [
        ("POST", VOICE_MODELS_PATH, "GET"),
        ("GET", "/voice/models/install", "POST"),
        ("GET", "/voice/models/cancel", "POST"),
        ("GET", "/voice/models/delete", "POST"),
        ("GET", "/voice/models/load", "POST"),
    ] {
        let response = handle_control_request(&plane, method, path, &json_headers(), b"{}");
        assert_eq!(response.status, 405, "{method} {path}");
        assert_eq!(response.header("allow"), Some(allow), "{method} {path}");
    }
}

#[test]
fn voice_models_install_and_load_fail_closed_with_structured_503s() {
    let plane = ControlPlane::default();
    let (status, body) = post(&plane, "/voice/models/install", json!({"id": "sensevoice"}));
    assert_eq!(status, 503, "{body}");
    assert_eq!(body["error"]["code"], "model_downloader_unavailable");
    assert!(!body.to_string().contains("token"));

    let (status, body) = post(
        &plane,
        "/voice/models/install",
        json!({"id": "sensevoice", "url": "https://models.example.test/sensevoice.bin", "sha256": "abc"}),
    );
    assert_eq!(status, 503);
    assert_eq!(body["error"]["code"], "model_downloader_unavailable");
    let (status, body) = post(
        &plane,
        "/voice/models/install",
        json!({"id": "new-model", "path": "/tmp/models/new-model"}),
    );
    assert_eq!(status, 503);
    assert_eq!(body["error"]["code"], "model_downloader_unavailable");

    let (status, body) = post(&plane, "/voice/models/install", json!({"id": "unknown"}));
    assert_eq!(status, 404);
    assert_eq!(body["error"]["code"], "model_not_found");

    let (status, body) = post(&plane, "/voice/models/load", json!({"id": "sensevoice"}));
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["error"]["code"], "model_not_installed");
    let (status, body) = post(&plane, "/voice/models/load", json!({"id": "unknown"}));
    assert_eq!(status, 404);
    assert_eq!(body["error"]["code"], "model_not_found");

    let mut installed = default_registry();
    assert!(installed.install("whisper"));
    let plane = with_registry(installed);
    let (status, body) = post(&plane, "/voice/models/load", json!({"id": "whisper"}));
    assert_eq!(status, 503, "{body}");
    assert_eq!(body["error"]["code"], "model_runtime_unavailable");
    let (status, body) = send(&plane, "GET", "/voice/models", None);
    assert_eq!(status, 200);
    let whisper = body["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|model| model["id"] == "whisper")
        .unwrap();
    assert_eq!(whisper["state"], "installed");
    assert_eq!(whisper["installed"], true);
    assert_eq!(whisper["loaded"], false);
}

#[test]
fn voice_models_cancel_delete_and_loading_state_machine_are_real() {
    let plane = ControlPlane::default();
    let (status, body) = post(&plane, "/voice/models/cancel", json!({"id": "sensevoice"}));
    assert_eq!(status, 409);
    assert_eq!(body["error"]["code"], "model_not_installing");
    let (status, body) = post(&plane, "/voice/models/cancel", json!({"id": "unknown"}));
    assert_eq!(status, 404);
    assert_eq!(body["error"]["code"], "model_not_found");

    let mut installing = default_registry();
    installing.begin_install("sensevoice").unwrap();
    let plane = with_registry(installing);
    let (status, body) = post(&plane, "/voice/models/cancel", json!({"id": "sensevoice"}));
    assert_eq!(status, 200, "{body}");
    let model = body["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|model| model["id"] == "sensevoice")
        .unwrap();
    assert_eq!(model["state"], "not_installed");

    let plane = ControlPlane::default();
    let (status, body) = post(&plane, "/voice/models/delete", json!({"id": "sensevoice"}));
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["count"], 2);
    assert!(!body["models"]
        .as_array()
        .unwrap()
        .iter()
        .any(|model| model["id"] == "sensevoice"));
    let (status, body) = post(&plane, "/voice/models/delete", json!({"id": "sensevoice"}));
    assert_eq!(status, 404);
    assert_eq!(body["error"]["code"], "model_not_found");

    let mut loaded = default_registry();
    assert!(loaded.install("whisper"));
    assert!(loaded.load("whisper"));
    let plane = with_registry(loaded);
    let (status, body) = send(&plane, "GET", "/voice/models", None);
    assert_eq!(status, 200);
    assert_eq!(body["active"]["stt"], "whisper");
    let (status, body) = post(&plane, "/voice/models/load", json!({"id": "whisper"}));
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["active"]["stt"], "whisper");
    let (status, body) = post(&plane, "/voice/models/delete", json!({"id": "whisper"}));
    assert_eq!(status, 409);
    assert_eq!(body["error"]["code"], "model_busy");

    let mut loading = default_registry();
    assert!(loading.install("whisper"));
    loading
        .begin_load("whisper", ModelPermission::granted())
        .unwrap();
    let plane = with_registry(loading);
    let (status, body) = post(&plane, "/voice/models/load", json!({"id": "whisper"}));
    assert_eq!(status, 409);
    assert_eq!(body["error"]["code"], "model_busy");
    let (status, body) = post(&plane, "/voice/models/delete", json!({"id": "whisper"}));
    assert_eq!(status, 409);
    assert_eq!(body["error"]["code"], "model_busy");

    let mut failed = default_registry();
    failed.begin_install("sensevoice").unwrap();
    let _ = failed.complete_install("sensevoice", Some("bad"), Some("good"));
    let plane = with_registry(failed);
    let (status, body) = send(&plane, "GET", "/voice/models", None);
    assert_eq!(status, 200);
    let sensevoice = body["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|model| model["id"] == "sensevoice")
        .unwrap();
    assert_eq!(sensevoice["state"], "failed");
    assert!(sensevoice["lastError"].as_str().unwrap().contains("sha"));
    let (status, body) = post(&plane, "/voice/models/load", json!({"id": "sensevoice"}));
    assert_eq!(status, 409);
    assert_eq!(body["error"]["code"], "model_not_installed");
}

#[test]
fn voice_models_reject_bad_bodies_and_ids() {
    let plane = ControlPlane::default();
    let response = handle_control_request(&plane, "POST", "/voice/models/cancel", &[], b"{}");
    assert_eq!(response.status, 415);
    let response = handle_control_request(
        &plane,
        "POST",
        "/voice/models/cancel",
        &json_headers(),
        b"{bad",
    );
    assert_eq!(response.status, 400);
    for (path, body) in [
        ("/voice/models/install", json!({})),
        ("/voice/models/install", json!({"id": 5})),
        ("/voice/models/install", json!({"id": ""})),
        ("/voice/models/install", json!({"id": "bad id"})),
        (
            "/voice/models/install",
            json!({"id": "sensevoice", "url": 5}),
        ),
        (
            "/voice/models/install",
            json!({"id": "sensevoice", "sha256": ""}),
        ),
        (
            "/voice/models/install",
            json!({"id": "sensevoice", "unknown": true}),
        ),
        (
            "/voice/models/cancel",
            json!({"id": "sensevoice", "extra": true}),
        ),
        ("/voice/models/delete", json!({})),
        ("/voice/models/load", json!({"id": "../evil"})),
    ] {
        let (status, response) = post(&plane, path, body.clone());
        assert_eq!(status, 400, "{path} {body}: {response}");
        assert_eq!(response["error"]["code"], "invalid_args");
    }
    // Ensure the invalid install request did not mutate the registry.
    let (_, list) = send(&plane, "GET", "/voice/models", None);
    assert_eq!(list["count"], 3);
    // Sanity check constants resolve (keeps path contract discoverable in tests).
    assert_eq!(VOICE_MODELS_CANCEL_PATH, "/voice/models/cancel");
}
