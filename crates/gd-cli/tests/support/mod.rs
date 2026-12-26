#![allow(dead_code)]
#![allow(unused_imports)]

pub mod update;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(unix)]
pub mod bench_helper;

static NEXT: AtomicU64 = AtomicU64::new(1);

pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(name: &str) -> Self {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("gd-cli-it-{}-{}-{name}", std::process::id(), id));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[cfg(unix)]
pub mod helper {
    use super::*;
    use serde_json::{json, Value};
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    pub struct FakeHelper {
        path: PathBuf,
        seen: Arc<Mutex<Vec<Value>>>,
        stop: Arc<AtomicBool>,
        handle: Option<JoinHandle<()>>,
    }

    impl FakeHelper {
        pub fn start(name: &str, auth: Option<&str>) -> Self {
            let path = std::env::temp_dir().join(format!(
                "gdh-{}-{}.sock",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::SeqCst)
            ));
            let _ = std::fs::remove_file(&path);
            let listener = UnixListener::bind(&path).expect("bind fake helper socket");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
                .expect("chmod fake helper socket");
            listener
                .set_nonblocking(true)
                .expect("nonblocking listener");
            let seen = Arc::new(Mutex::new(Vec::new()));
            let seen_server = seen.clone();
            let stop = Arc::new(AtomicBool::new(false));
            let stop_server = stop.clone();
            let auth = auth.map(str::to_string);
            let thread_name = format!("fake-helper-{name}");
            let handle = thread::Builder::new()
                .name(thread_name)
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
                                    seen_server
                                        .lock()
                                        .unwrap_or_else(|e| e.into_inner())
                                        .push(request.clone());
                                    let response = handle_request(&request, auth.as_deref());
                                    let _ = writeln!(writer, "{response}");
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
                .expect("spawn fake helper");
            Self {
                path,
                seen,
                stop,
                handle: Some(handle),
            }
        }

        pub fn path(&self) -> &Path {
            &self.path
        }

        pub fn seen(&self) -> Vec<Value> {
            self.seen.lock().unwrap_or_else(|e| e.into_inner()).clone()
        }

        pub fn seen_ops(&self) -> Vec<String> {
            self.seen()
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

    impl Drop for FakeHelper {
        fn drop(&mut self) {
            self.stop_inner();
        }
    }

    fn ok_reply(req: &Value, payload: Value) -> String {
        let mut object = payload.as_object().cloned().unwrap_or_default();
        object.insert("id".into(), req["id"].clone());
        object.insert("ok".into(), json!(true));
        Value::Object(object).to_string()
    }

    fn err_reply(req: &Value, code: &str, message: &str) -> String {
        json!({
            "id": req["id"],
            "ok": false,
            "code": code,
            "error": format!("{code}: {message}"),
        })
        .to_string()
    }

    fn handle_request(req: &Value, auth: Option<&str>) -> String {
        if let Some(expected) = auth {
            if req.get("auth").and_then(Value::as_str) != Some(expected) {
                return err_reply(req, "auth_failed", "missing or invalid auth token");
            }
        }
        match req.get("op").and_then(Value::as_str) {
            Some("ping") => ok_reply(req, json!({"pong": true})),
            Some("health") => ok_reply(
                req,
                json!({
                    "pid": 4242,
                    "session": "unlocked",
                    "accessibility": true,
                    "screenRecording": true,
                }),
            ),
            Some("ax") => ok_reply(req, json!({"text": "0 window Safari", "app": req["app"]})),
            Some("click") => ok_reply(
                req,
                json!({
                    "app": req["app"],
                    "effect": "confirmed",
                    "route": "pid-events",
                    "verified": true,
                }),
            ),
            Some("type") => ok_reply(
                req,
                json!({"app": req["app"], "effect": "confirmed", "verified": true}),
            ),
            Some("key") => ok_reply(
                req,
                json!({"app": req["app"], "effect": "unverifiable", "route": "pid-events"}),
            ),
            Some("drag") | Some("scroll") => ok_reply(
                req,
                json!({"app": req["app"], "effect": "unverifiable", "route": "pid-events"}),
            ),
            Some("act") => ok_reply(req, json!({"effect": "confirmed", "route": "ax"})),
            Some("tts.voices") => ok_reply(
                req,
                json!({
                    "voices": [{
                        "id": "com.apple.voice.compact.zh-CN.Tingting",
                        "name": "Tingting",
                        "language": "zh-CN",
                        "quality": "default"
                    }],
                    "count": 1,
                    "total": 1,
                    "limit": req.get("limit").and_then(Value::as_u64).unwrap_or(100)
                }),
            ),
            Some("tts.speak") => ok_reply(
                req,
                json!({
                    "audio_end_id": "audio-end-fake",
                    "utterance_id": "utt-fake",
                    "speech_fallback": true,
                    "speaking": true
                }),
            ),
            Some("reset") => ok_reply(req, json!({"reset": true})),
            Some(other) => err_reply(req, "unsupported", other),
            None => err_reply(req, "invalid_args", "missing op"),
        }
    }
}
