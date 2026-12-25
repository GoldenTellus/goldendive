#![cfg(unix)]
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use gd_core::{CommandSink, Executor, FrameSource, QuerySource, WaitOutcome};
use gd_mcp::helper_backend::{HelperBackend, HelperCall};
use gd_mcp::helper_executor::HelperExecutor;
use gd_mcp::helper_socket::SocketHelperCall;
use gd_mcp::{dispatch, CoreToolHandler, LiveRuntimeBackend, ToolResult};
use gd_platform::{HelperRequest, PlatformError};
use gd_protocol::Mode;
use serde_json::{json, Value};

type Handler = Arc<dyn Fn(&Value) -> Action + Send + Sync>;

enum Action {
    Reply(String),
    Close,
    SleepThenClose(Duration),
}

fn ok_reply(req: &Value, payload: Value) -> Action {
    let mut object = payload.as_object().cloned().unwrap_or_default();
    object.insert("id".into(), req["id"].clone());
    object.insert("ok".into(), json!(true));
    Action::Reply(Value::Object(object).to_string())
}

fn err_reply(req: &Value, code: &str, message: &str) -> Action {
    Action::Reply(
        json!({
            "id": req["id"],
            "ok": false,
            "code": code,
            "error": format!("{code}: {message}"),
        })
        .to_string(),
    )
}

struct FakeServer {
    path: PathBuf,
    seen: Arc<Mutex<Vec<Value>>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl FakeServer {
    fn start(name: &str, handler: impl Fn(&Value) -> Action + Send + Sync + 'static) -> Self {
        let path =
            std::env::temp_dir().join(format!("gd-mcp-helper-{name}-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen_server = seen.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_server = stop.clone();
        let handler: Handler = Arc::new(handler);
        let handle = thread::spawn(move || {
            while !stop_server.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let Ok(mut writer) = stream.try_clone() else {
                            continue;
                        };
                        let mut reader = BufReader::new(stream);
                        loop {
                            let mut line = String::new();
                            match reader.read_line(&mut line) {
                                Ok(0) | Err(_) => break,
                                Ok(_) => {}
                            }
                            let trimmed = line.trim();
                            if trimmed.is_empty() {
                                continue;
                            }
                            let Ok(req) = serde_json::from_str::<Value>(trimmed) else {
                                let _ = writeln!(writer, "not json");
                                break;
                            };
                            seen_server.lock().unwrap().push(req.clone());
                            match handler(&req) {
                                Action::Reply(reply) => {
                                    let _ = writeln!(writer, "{reply}");
                                    let _ = writer.flush();
                                }
                                Action::Close => break,
                                Action::SleepThenClose(duration) => {
                                    thread::sleep(duration);
                                    break;
                                }
                            }
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            path,
            seen,
            stop,
            handle: Some(handle),
        }
    }

    fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

fn call(handler: &CoreToolHandler, name: &str, args: Value) -> ToolResult {
    dispatch(handler, name, &args)
}

fn error_code(result: &ToolResult) -> String {
    assert!(result.is_error, "expected error, got: {}", result.content);
    result.structured_content.as_ref().unwrap()["error"]["code"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn socket_round_trips_health_and_ax_with_auth() {
    let server = FakeServer::start("roundtrip", |req| {
        if req["auth"].as_str() != Some("s3cret") {
            return err_reply(req, "auth_failed", "missing or invalid auth token");
        }
        match req["op"].as_str() {
            Some("health") => ok_reply(
                req,
                json!({"pid": 7, "accessibility": true, "screenRecording": false}),
            ),
            Some("ax") => ok_reply(req, json!({"text": "0 window Safari"})),
            Some(other) => err_reply(req, "unsupported", other),
            None => err_reply(req, "invalid_args", "missing op"),
        }
    });
    let call_impl = SocketHelperCall::new(&server.path)
        .with_auth_token(Some("s3cret".into()))
        .with_timeout(Duration::from_secs(1));
    let backend = HelperBackend::new(call_impl);
    let handler = CoreToolHandler::new().with_backend(Arc::new(backend));

    let status = call(&handler, "status", json!({}));
    assert!(!status.is_error, "{}", status.content);
    let structured = status.structured_content.unwrap();
    assert_eq!(structured["source"], "helper");
    assert_eq!(structured["helper"]["pid"], 7);

    let observe = call(&handler, "observe", json!({"app": "Safari"}));
    assert!(!observe.is_error, "{}", observe.content);
    assert_eq!(
        observe.structured_content.unwrap()["text"],
        "0 window Safari"
    );

    let seen = server.seen.lock().unwrap().clone();
    let ops: Vec<&str> = seen
        .iter()
        .filter_map(|request| request["op"].as_str())
        .collect();
    assert_eq!(ops, vec!["health", "ax"]);
    assert!(seen.iter().all(|request| request["auth"] == "s3cret"));

    // Wrong auth token is surfaced as a structured auth error.
    let wrong = SocketHelperCall::new(&server.path)
        .with_auth_token(Some("wrong".into()))
        .with_timeout(Duration::from_secs(1));
    let error = wrong
        .call(HelperRequest::new(1, "health"))
        .expect_err("wrong token must fail");
    assert!(matches!(error, PlatformError::Auth(_)), "{error:?}");
    let handler = CoreToolHandler::new().with_backend(Arc::new(HelperBackend::new(wrong)));
    assert_eq!(
        error_code(&call(&handler, "status", json!({}))),
        "helper_auth_failed"
    );
    server.stop();
}

#[test]
fn socket_errors_are_structured_for_timeout_closed_and_malformed() {
    let timeout_server = FakeServer::start("timeout", |_req| {
        Action::SleepThenClose(Duration::from_millis(300))
    });
    let timeout_call =
        SocketHelperCall::new(&timeout_server.path).with_timeout(Duration::from_millis(80));
    let error = timeout_call
        .call(HelperRequest::new(1, "health"))
        .expect_err("must time out");
    assert!(matches!(error, PlatformError::Timeout), "{error:?}");
    let handler = CoreToolHandler::new().with_backend(Arc::new(HelperBackend::new(timeout_call)));
    let started = std::time::Instant::now();
    assert_eq!(
        error_code(&call(&handler, "status", json!({}))),
        "helper_timeout"
    );
    assert!(started.elapsed() < Duration::from_millis(500));
    timeout_server.stop();

    let closed_server = FakeServer::start("closed", |_req| Action::Close);
    let closed_call =
        SocketHelperCall::new(&closed_server.path).with_timeout(Duration::from_secs(1));
    let error = closed_call
        .call(HelperRequest::new(1, "health"))
        .expect_err("closed connection must fail");
    assert!(
        matches!(&error, PlatformError::Io(message) if message.contains("closed")),
        "{error:?}"
    );
    let handler = CoreToolHandler::new().with_backend(Arc::new(HelperBackend::new(closed_call)));
    assert_eq!(
        error_code(&call(&handler, "status", json!({}))),
        "helper_io"
    );
    closed_server.stop();

    let malformed_server = FakeServer::start("malformed", |_req| Action::Reply("not json".into()));
    let malformed_call =
        SocketHelperCall::new(&malformed_server.path).with_timeout(Duration::from_secs(1));
    let error = malformed_call
        .call(HelperRequest::new(1, "health"))
        .expect_err("malformed reply must fail");
    assert!(matches!(error, PlatformError::Protocol(_)), "{error:?}");
    let handler = CoreToolHandler::new().with_backend(Arc::new(HelperBackend::new(malformed_call)));
    assert_eq!(
        error_code(&call(&handler, "status", json!({}))),
        "helper_protocol"
    );
    malformed_server.stop();
}

#[test]
fn socket_rejects_loose_permissions_and_symlinks() {
    let path =
        std::env::temp_dir().join(format!("gd-mcp-helper-loose-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o666)).unwrap();
    let call_impl = SocketHelperCall::new(&path).with_timeout(Duration::from_millis(200));
    let error = call_impl
        .call(HelperRequest::new(1, "health"))
        .expect_err("loose permissions must be refused");
    assert!(matches!(error, PlatformError::Protocol(_)), "{error:?}");

    let link = std::env::temp_dir().join(format!("gd-mcp-helper-link-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(&path, &link).unwrap();
    let error = SocketHelperCall::new(&link)
        .call(HelperRequest::new(1, "health"))
        .expect_err("symlink must be refused");
    assert!(matches!(error, PlatformError::Protocol(_)), "{error:?}");
    drop(listener);
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(&link);
}

#[test]
fn socket_errors_never_block_when_helper_never_answers() {
    let server = FakeServer::start("hang", |_req| {
        Action::SleepThenClose(Duration::from_millis(500))
    });
    let call_impl = SocketHelperCall::new(&server.path).with_timeout(Duration::from_millis(60));
    let started = std::time::Instant::now();
    let result = call_impl.call(HelperRequest::new(1, "health"));
    assert!(result.is_err());
    assert!(started.elapsed() < Duration::from_millis(400));
    server.stop();
}

#[test]
fn helper_executor_dispatches_and_reads_over_socket() {
    let ax_calls = Arc::new(AtomicUsize::new(0));
    let ax_counter = ax_calls.clone();
    let server = FakeServer::start("executor", move |req| match req["op"].as_str() {
        Some("frame") => ok_reply(
            req,
            json!({"width": 1000, "height": 500, "hash": "h1", "format": "png"}),
        ),
        Some("hash") => ok_reply(req, json!({"hash": "h1", "width": 1000, "height": 500})),
        Some("ax") => {
            let count = ax_counter.fetch_add(1, Ordering::SeqCst);
            let text = if count == 0 { "loading" } else { "Saved" };
            ok_reply(req, json!({"text": text}))
        }
        Some("click") => ok_reply(
            req,
            json!({"app": "Safari", "effect": "unverifiable", "route": "pid-events"}),
        ),
        Some("type") => ok_reply(
            req,
            json!({"app": "Safari", "effect": "confirmed", "verified": true, "via": "ax-insert"}),
        ),
        Some("key") => ok_reply(
            req,
            json!({"app": "Safari", "effect": "unverifiable", "route": "pid-events"}),
        ),
        Some("reset") => ok_reply(req, json!({"reset": true})),
        Some(other) => err_reply(req, "unsupported", other),
        None => err_reply(req, "invalid_args", "missing op"),
    });

    let executor = Arc::new(HelperExecutor::new(
        SocketHelperCall::new(&server.path).with_timeout(Duration::from_secs(1)),
    ));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let frame = executor.frame(Some("Safari")).await.unwrap();
        assert_eq!((frame.width, frame.height), (1000, 500));
        assert_eq!(frame.hash, "h1");
        let hash = executor.hash(Some("Safari")).await.unwrap();
        assert_eq!(hash, "h1");
        let observation = executor.observe(Some("Safari")).await.unwrap();
        assert_eq!(observation.text, "loading");
        let outcome = executor
            .wait_until(&gd_core::Condition::AxContains("Saved".into()), 500)
            .await
            .unwrap();
        assert_eq!(outcome, WaitOutcome::Matched);
        let plan = gd_core::ActionPlan::new(
            "p1",
            Mode::Background,
            vec![
                gd_core::Step::new("s1", "pointer.click").with_args(json!({"click": [10, 20]})),
                gd_core::Step::new("s2", "text.type").with_args(json!({"type": "hi"})),
                gd_core::Step::new("s3", "key.chord").with_args(json!({"key": "a"})),
            ],
        )
        .with_app("Safari");
        let click = executor.dispatch(&plan, &plan.steps[0]).await.unwrap();
        assert_eq!(click.effect, gd_core::ActionEffect::Unverifiable);
        let typed = executor.dispatch(&plan, &plan.steps[1]).await.unwrap();
        assert_eq!(typed.effect, gd_core::ActionEffect::Confirmed);
        let keyed = executor.dispatch(&plan, &plan.steps[2]).await.unwrap();
        assert_eq!(keyed.effect, gd_core::ActionEffect::Unverifiable);
    });

    let seen = server.seen.lock().unwrap().clone();
    let ops: Vec<&str> = seen
        .iter()
        .filter_map(|request| request["op"].as_str())
        .collect();
    assert_eq!(
        ops,
        vec!["frame", "hash", "ax", "ax", "click", "type", "key"]
    );
    let click = seen
        .iter()
        .find(|request| request["op"] == "click")
        .unwrap();
    assert_eq!(click["app"], "Safari");
    assert_eq!(click["x"], 10.0);
    assert_eq!(click["y"], 20.0);
    let typed = seen.iter().find(|request| request["op"] == "type").unwrap();
    assert_eq!(typed["text"], "hi");
    let keyed = seen.iter().find(|request| request["op"] == "key").unwrap();
    assert_eq!(keyed["key"], "a");
    server.stop();
}

#[test]
fn live_runtime_act_over_socket_helper_dispatches_steps() {
    let server = FakeServer::start("live-act", |req| match req["op"].as_str() {
        Some("click") => ok_reply(
            req,
            json!({"app": "Safari", "effect": "unverifiable", "route": "pid-events"}),
        ),
        Some("type") => ok_reply(
            req,
            json!({"app": "Safari", "effect": "confirmed", "verified": true}),
        ),
        Some("key") => ok_reply(
            req,
            json!({"app": "Safari", "effect": "unverifiable", "route": "pid-events"}),
        ),
        Some("reset") => ok_reply(req, json!({"reset": true})),
        Some(other) => err_reply(req, "unsupported", other),
        None => err_reply(req, "invalid_args", "missing op"),
    });
    let runtime = LiveRuntimeBackend::from_helper_socket(&server.path);
    let handler = CoreToolHandler::new()
        .with_mode(Mode::Background)
        .with_backend(Arc::new(runtime));
    let result = call(
        &handler,
        "act",
        json!({
            "app": "Safari",
            "steps": [
                {"click": [10, 20]},
                {"type": "hi"},
                {"key": "a"}
            ]
        }),
    );
    assert!(!result.is_error, "{}", result.content);
    let structured = result.structured_content.unwrap();
    assert_eq!(structured["effect"], "unverifiable");
    assert_eq!(structured["steps_run"], 3);
    assert_eq!(structured["receipts"].as_array().unwrap().len(), 3);

    let seen = server.seen.lock().unwrap().clone();
    let ops: Vec<&str> = seen
        .iter()
        .filter_map(|request| request["op"].as_str())
        .collect();
    assert_eq!(ops, vec!["click", "type", "key", "reset"]);
    assert!(seen.iter().all(|request| request["app"] == "Safari"));
    server.stop();
}

#[test]
fn live_runtime_helper_unavailable_is_capability_unavailable() {
    let missing =
        std::env::temp_dir().join(format!("gd-mcp-helper-missing-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&missing);
    let runtime = LiveRuntimeBackend::from_helper_socket(&missing);
    let handler = CoreToolHandler::new()
        .with_mode(Mode::Background)
        .with_backend(Arc::new(runtime));
    assert_eq!(
        error_code(&call(&handler, "status", json!({}))),
        "capability_unavailable"
    );
    assert_eq!(
        error_code(&call(
            &handler,
            "act",
            json!({"app": "Safari", "steps": [{"click": [1, 2]}]})
        )),
        "capability_unavailable"
    );
    let _ = std::fs::remove_file(&missing);
}

#[test]
fn socket_helper_ignores_mismatched_reply_ids() {
    // The helper protocol requires matching ids; a wrong id is a protocol error.
    let server = FakeServer::start("mismatch", |req| {
        let mut value = json!({"id": 999, "ok": true, "pid": 1});
        if req["id"] == 999 {
            value["id"] = json!(1);
        }
        Action::Reply(value.to_string())
    });
    let call_impl = SocketHelperCall::new(&server.path).with_timeout(Duration::from_secs(1));
    let error = call_impl
        .call(HelperRequest::new(1, "health"))
        .expect_err("id mismatch must be rejected");
    assert!(matches!(error, PlatformError::Protocol(_)), "{error:?}");
    server.stop();
}
