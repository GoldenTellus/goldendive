//! Scripted owner-only Unix socket helper for bench integration tests.
#![cfg(unix)]
#![allow(dead_code)]

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde_json::{json, Value};

#[derive(Clone, Default)]
pub struct HelperScript {
    pub auth: Option<String>,
    pub fail_frame: Option<(String, String)>,
    pub echo_auth_on_error: bool,
    pub delay_ms: u64,
}

impl HelperScript {
    pub fn with_auth(auth: &str) -> Self {
        Self {
            auth: Some(auth.to_string()),
            ..Self::default()
        }
    }
}

pub struct ScriptedHelper {
    path: PathBuf,
    requests: Arc<Mutex<Vec<Value>>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl ScriptedHelper {
    pub fn start_at(path: PathBuf, script: HelperScript) -> Self {
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).expect("bind scripted helper socket");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
            .expect("chmod scripted helper socket");
        listener
            .set_nonblocking(true)
            .expect("nonblocking scripted helper");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let requests_server = requests.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_server = stop.clone();
        let handle = thread::Builder::new()
            .name("gd-bench-scripted-helper".into())
            .spawn(move || {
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
                                let Ok(request) = serde_json::from_str::<Value>(trimmed) else {
                                    let _ = writeln!(writer, "not json");
                                    let _ = writer.flush();
                                    break;
                                };
                                requests_server
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .push(request.clone());
                                if script.delay_ms > 0 {
                                    thread::sleep(Duration::from_millis(script.delay_ms));
                                }
                                let response = handle_request(&request, &script);
                                if writeln!(writer, "{response}").is_err() {
                                    break;
                                }
                                let _ = writer.flush();
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
            })
            .expect("spawn scripted helper");
        Self {
            path,
            requests,
            stop,
            handle: Some(handle),
        }
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn requests(&self) -> Vec<Value> {
        self.requests
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn seen_ops(&self) -> Vec<String> {
        self.requests()
            .iter()
            .filter_map(|request| request["op"].as_str().map(str::to_string))
            .collect()
    }

    pub fn stop(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

impl Drop for ScriptedHelper {
    fn drop(&mut self) {
        self.stop_inner();
    }
}

fn ok_reply(request: &Value, payload: Value) -> String {
    let mut object = payload.as_object().cloned().unwrap_or_default();
    object.insert("id".into(), request["id"].clone());
    object.insert("ok".into(), json!(true));
    Value::Object(object).to_string()
}

fn err_reply(request: &Value, code: &str, reason: &str) -> String {
    json!({
        "id": request["id"],
        "ok": false,
        "code": code,
        "error": format!("{code}: {reason}"),
    })
    .to_string()
}

fn handle_request(request: &Value, script: &HelperScript) -> String {
    if let Some(expected) = &script.auth {
        let supplied = request.get("auth").and_then(Value::as_str);
        if supplied != Some(expected.as_str()) {
            let reason = if script.echo_auth_on_error {
                format!("invalid auth token {}", supplied.unwrap_or(""))
            } else {
                "missing or invalid auth token".into()
            };
            return err_reply(request, "auth_failed", &reason);
        }
    }
    let app = request.get("app").cloned().unwrap_or(Value::Null);
    match request.get("op").and_then(Value::as_str) {
        Some("ping") => ok_reply(request, json!({"pong": true})),
        Some("health") => ok_reply(
            request,
            json!({
                "pid": 4242,
                "session": "unlocked",
                "accessibility": true,
                "screenRecording": true,
            }),
        ),
        Some("ax") => ok_reply(request, json!({"text": "0 window Finder", "app": app})),
        Some("frame") => {
            if let Some((code, reason)) = &script.fail_frame {
                return err_reply(request, code, reason);
            }
            ok_reply(
                request,
                json!({"width": 1280, "height": 800, "seq": 1, "app": app}),
            )
        }
        Some(other) => err_reply(request, "unsupported", other),
        None => err_reply(request, "invalid_args", "missing op"),
    }
}
