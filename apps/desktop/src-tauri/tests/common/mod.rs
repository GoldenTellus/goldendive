#![allow(dead_code)]

//! Hermetic fake Unix helper socket + service builders for desktop session tests.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use gd_core::FakeExecutor;
use goldendive_desktop_lib::session::{DesktopTaskRuntime, SessionService, SubmitTaskRequest};
use serde_json::{json, Value};

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

pub struct FakeHelper {
    dir: PathBuf,
    path: PathBuf,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    requests: Arc<Mutex<Vec<Value>>>,
}

impl FakeHelper {
    pub fn start(label: &str) -> Self {
        Self::start_with(label, default_response)
    }

    pub fn start_with(
        label: &str,
        respond: impl Fn(&Value) -> Value + Send + Sync + 'static,
    ) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let dir = PathBuf::from(format!("/tmp/gd-ds-{}-{label}-{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create fake helper dir");
        let path = dir.join("h.sock");
        let listener = UnixListener::bind(&path).expect("bind fake helper socket");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
            .expect("chmod fake helper socket");
        listener
            .set_nonblocking(true)
            .expect("nonblocking listener");
        let stop = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop_thread = stop.clone();
        let recorded = requests.clone();
        let respond = Arc::new(respond);
        let join = thread::spawn(move || {
            while !stop_thread.load(Ordering::SeqCst) {
                let (stream, _) = match listener.accept() {
                    Ok(pair) => pair,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(_) => break,
                };
                let recorded = recorded.clone();
                let respond = respond.clone();
                thread::spawn(move || {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                    let Ok(clone) = stream.try_clone() else {
                        return;
                    };
                    let mut reader = BufReader::new(clone);
                    let mut line = String::new();
                    loop {
                        line.clear();
                        match reader.read_line(&mut line) {
                            Ok(0) | Err(_) => return,
                            Ok(_) => {}
                        }
                        let request: Value = match serde_json::from_str(line.trim()) {
                            Ok(value) => value,
                            Err(_) => continue,
                        };
                        recorded
                            .lock()
                            .expect("requests lock")
                            .push(request.clone());
                        let response = respond(&request);
                        let mut writer = &stream;
                        if writer.write_all(response.to_string().as_bytes()).is_err()
                            || writer.write_all(b"\n").is_err()
                            || writer.flush().is_err()
                        {
                            return;
                        }
                        if matches!(
                            request.get("op").and_then(Value::as_str),
                            Some("shutdown" | "bye")
                        ) {
                            return;
                        }
                    }
                });
            }
        });
        Self {
            dir,
            path,
            stop,
            join: Some(join),
            requests,
        }
    }

    pub fn path(&self) -> PathBuf {
        self.path.clone()
    }

    pub fn requests(&self) -> Vec<Value> {
        self.requests.lock().expect("requests lock").clone()
    }

    pub fn ops(&self) -> Vec<String> {
        self.requests()
            .iter()
            .filter_map(|request| request.get("op").and_then(Value::as_str))
            .map(str::to_string)
            .collect()
    }
}

impl Drop for FakeHelper {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub fn default_response(request: &Value) -> Value {
    let id = request.get("id").cloned().unwrap_or(json!(1));
    let op = request.get("op").and_then(Value::as_str).unwrap_or("");
    match op {
        "health" => json!({
            "id": id,
            "ok": true,
            "pid": 4242,
            "version": "0.1.0",
            "accessibility": true,
            "screenRecording": true,
            "auth_required": false,
            "session": "active",
        }),
        "ax" => json!({"id": id, "ok": true, "text": "observed text"}),
        "click" | "type" => json!({"id": id, "ok": true, "verified": true, "route": "ax"}),
        "key" => json!({"id": id, "ok": true, "route": "post"}),
        "open" => json!({"id": id, "ok": true, "opened": true, "kind": "app"}),
        "reset" => json!({"id": id, "ok": true}),
        _ => json!({"id": id, "ok": true}),
    }
}

pub fn helper_service(helper: &FakeHelper, token: Option<&str>) -> SessionService {
    SessionService::from_helper_socket(Some(helper.path()), token.map(str::to_string))
}

pub fn executor_service() -> (Arc<FakeExecutor>, SessionService) {
    let executor = Arc::new(FakeExecutor::new());
    let service = SessionService::from_executor(executor.clone());
    (executor, service)
}

pub fn request(instruction: &str, mode: &str) -> SubmitTaskRequest {
    SubmitTaskRequest {
        instruction: instruction.to_string(),
        apps: Some(vec!["Safari".into()]),
        mode: Some(mode.to_string()),
        ..SubmitTaskRequest::default()
    }
}

pub fn helper_service_with_planner(
    helper: &FakeHelper,
    planner: Arc<dyn goldendive_desktop_lib::session::planner::ModelLinePlanner>,
) -> SessionService {
    let runtime = DesktopTaskRuntime::from_helper_socket(Some(helper.path()), None)
        .with_model_planner(planner);
    SessionService::new(runtime)
}
