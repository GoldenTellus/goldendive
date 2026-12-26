use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde_json::{json, Value};

use super::auth::SharedHelperAuth;
use super::manager::{
    preflight_parts, resolve_helper_binary, HelperManager, HelperTimeouts, HELPER_TCC_NOTE,
};
use super::process::{CapturedOutput, ChildProcess, ProcessSpawner, ProcessStatus, SpawnSpec};
use crate::probe;

static NEXT_TEMP: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_TEMP.fetch_add(1, Ordering::SeqCst);
        let path = PathBuf::from(format!(
            "/tmp/gd-helper-mgr-{}-{label}-{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temp dir");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write_fake_binary(path: &Path, mode: u32) {
    std::fs::write(path, b"#!/bin/sh\nexit 99\n").expect("write fake binary");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
        .expect("chmod fake binary");
}

fn fast_timeouts() -> HelperTimeouts {
    HelperTimeouts {
        start: Duration::from_millis(220),
        poll: Duration::from_millis(5),
        probe: Duration::from_millis(120),
        shutdown_request: Duration::from_millis(100),
        shutdown_grace: Duration::from_millis(100),
        term_grace: Duration::from_millis(100),
        kill_grace: Duration::from_millis(100),
    }
}

struct ServerControl {
    exited: AtomicBool,
    exit_code: Mutex<Option<i32>>,
    terminate_called: AtomicBool,
    kill_called: AtomicBool,
    received_ops: Mutex<Vec<Value>>,
    stop: AtomicBool,
    require_token: bool,
    token: String,
    exit_on_shutdown: bool,
    ignore_term: bool,
    ignore_kill: bool,
}

impl ServerControl {
    fn new(
        require_token: bool,
        token: String,
        exit_on_shutdown: bool,
        ignore_term: bool,
        ignore_kill: bool,
    ) -> Self {
        Self {
            exited: AtomicBool::new(false),
            exit_code: Mutex::new(None),
            terminate_called: AtomicBool::new(false),
            kill_called: AtomicBool::new(false),
            received_ops: Mutex::new(Vec::new()),
            stop: AtomicBool::new(false),
            require_token,
            token,
            exit_on_shutdown,
            ignore_term,
            ignore_kill,
        }
    }

    fn exited_now(code: i32) -> Self {
        let control = Self::new(false, String::new(), false, false, false);
        control.exited.store(true, Ordering::SeqCst);
        *control.exit_code.lock().unwrap() = Some(code);
        control
    }

    fn mark_exit(&self, code: i32) {
        *self.exit_code.lock().unwrap() = Some(code);
        self.exited.store(true, Ordering::SeqCst);
    }

    fn ops(&self) -> Vec<String> {
        self.received_ops
            .lock()
            .unwrap()
            .iter()
            .filter_map(|value| value.get("op").and_then(Value::as_str))
            .map(str::to_string)
            .collect()
    }
}

struct TestServer {
    control: Arc<ServerControl>,
    join: Option<JoinHandle<()>>,
}

impl TestServer {
    fn start(
        path: &Path,
        require_token: bool,
        token: String,
        exit_on_shutdown: bool,
        ignore_term: bool,
        ignore_kill: bool,
    ) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let _ = std::fs::remove_file(path);
        let listener =
            UnixListener::bind(path).map_err(|error| format!("bind fake socket: {error}"))?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|error| error.to_string())?;
        listener
            .set_nonblocking(true)
            .map_err(|error| error.to_string())?;
        let control = Arc::new(ServerControl::new(
            require_token,
            token,
            exit_on_shutdown,
            ignore_term,
            ignore_kill,
        ));
        let thread_control = control.clone();
        let join = thread::spawn(move || serve(listener, thread_control));
        Ok(Self {
            control,
            join: Some(join),
        })
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.control.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn serve(listener: UnixListener, control: Arc<ServerControl>) {
    while !control.stop.load(Ordering::SeqCst) {
        let (stream, _) = match listener.accept() {
            Ok(pair) => pair,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(2));
                continue;
            }
            Err(_) => break,
        };
        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
        let Ok(clone) = stream.try_clone() else {
            continue;
        };
        let mut reader = BufReader::new(clone);
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            continue;
        }
        let request: Value = serde_json::from_str(line.trim()).unwrap_or(Value::Null);
        control.received_ops.lock().unwrap().push(request.clone());
        let id = request.get("id").and_then(Value::as_u64).unwrap_or(1);
        let op = request.get("op").and_then(Value::as_str).unwrap_or("");
        let auth = request.get("auth").and_then(Value::as_str);
        let auth_ok = !control.require_token || auth == Some(control.token.as_str());
        let response = if !auth_ok {
            json!({
                "id": id,
                "ok": false,
                "code": "auth_failed",
                "error": "auth_failed: missing or invalid auth token",
            })
        } else if op == "shutdown" || op == "bye" {
            if control.exit_on_shutdown {
                control.mark_exit(0);
            }
            json!({"id": id, "ok": true, "shutdown": true, "pid": 4242})
        } else if op == "health" {
            json!({
                "id": id,
                "ok": true,
                "pid": 4242,
                "version": "0.1.0",
                "accessibility": true,
                "screenRecording": true,
                "auth_required": control.require_token,
                "session": "active",
            })
        } else if matches!(op, "click" | "type" | "key" | "reset") {
            json!({"id": id, "ok": true, "verified": true, "route": "ax"})
        } else {
            json!({"id": id, "ok": true})
        };
        let mut stream = stream;
        let _ = stream.write_all(response.to_string().as_bytes());
        let _ = stream.write_all(b"\n");
        let _ = stream.flush();
    }
}

struct FakeChild {
    pid: u32,
    control: Arc<ServerControl>,
    output: CapturedOutput,
    server: Option<TestServer>,
}

impl ChildProcess for FakeChild {
    fn pid(&self) -> u32 {
        self.pid
    }

    fn try_wait(&mut self) -> Result<Option<ProcessStatus>, String> {
        if !self.control.exited.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let code = *self.control.exit_code.lock().unwrap();
        Ok(Some(ProcessStatus {
            code,
            success: code == Some(0),
        }))
    }

    fn terminate(&mut self) -> Result<(), String> {
        self.control.terminate_called.store(true, Ordering::SeqCst);
        if !self.control.ignore_term && !self.control.exited.load(Ordering::SeqCst) {
            self.control.mark_exit(0);
        }
        Ok(())
    }

    fn kill(&mut self) -> Result<(), String> {
        self.control.kill_called.store(true, Ordering::SeqCst);
        if !self.control.ignore_kill && !self.control.exited.load(Ordering::SeqCst) {
            self.control.mark_exit(9);
        }
        Ok(())
    }

    fn output(&self) -> CapturedOutput {
        self.output.clone()
    }
}

impl Drop for FakeChild {
    fn drop(&mut self) {
        if let Some(mut server) = self.server.take() {
            server.control.stop.store(true, Ordering::SeqCst);
            if let Some(join) = server.join.take() {
                let _ = join.join();
            }
        }
    }
}

#[derive(Clone)]
enum Behavior {
    Healthy {
        require_token: bool,
        exit_on_shutdown: bool,
        ignore_term: bool,
        ignore_kill: bool,
    },
    ExitEarly,
    NeverBind {
        ignore_term: bool,
        ignore_kill: bool,
    },
    FailSpawn(String),
}

struct SpawnerState {
    spawns: Mutex<Vec<SpawnSpec>>,
    last_control: Mutex<Option<Arc<ServerControl>>>,
}

#[derive(Clone)]
struct FakeSpawner {
    behavior: Behavior,
    state: Arc<SpawnerState>,
}

impl FakeSpawner {
    fn new(behavior: Behavior) -> Self {
        Self {
            behavior,
            state: Arc::new(SpawnerState {
                spawns: Mutex::new(Vec::new()),
                last_control: Mutex::new(None),
            }),
        }
    }

    fn spawns(&self) -> Vec<SpawnSpec> {
        self.state.spawns.lock().unwrap().clone()
    }

    fn spawn_count(&self) -> usize {
        self.state.spawns.lock().unwrap().len()
    }

    fn control(&self) -> Option<Arc<ServerControl>> {
        self.state.last_control.lock().unwrap().clone()
    }
}

impl ProcessSpawner for FakeSpawner {
    fn spawn(&self, spec: &SpawnSpec) -> Result<Box<dyn ChildProcess>, String> {
        self.state.spawns.lock().unwrap().push(spec.clone());
        match &self.behavior {
            Behavior::FailSpawn(message) => Err(message.clone()),
            Behavior::ExitEarly => {
                let token = spec
                    .env
                    .iter()
                    .find(|(key, _)| key == probe::HELPER_TOKEN_ENV)
                    .map(|(_, value)| value.clone())
                    .unwrap_or_default();
                let control = Arc::new(ServerControl::exited_now(1));
                Ok(Box::new(FakeChild {
                    pid: 4243,
                    control,
                    output: CapturedOutput {
                        stdout: String::new(),
                        stderr: format!("fatal: helper failed token={token}"),
                        truncated: false,
                    },
                    server: None,
                }))
            }
            Behavior::NeverBind {
                ignore_term,
                ignore_kill,
            } => {
                let control = Arc::new(ServerControl::new(
                    false,
                    String::new(),
                    false,
                    *ignore_term,
                    *ignore_kill,
                ));
                *self.state.last_control.lock().unwrap() = Some(control.clone());
                Ok(Box::new(FakeChild {
                    pid: 4244,
                    control,
                    output: CapturedOutput::default(),
                    server: None,
                }))
            }
            Behavior::Healthy {
                require_token,
                exit_on_shutdown,
                ignore_term,
                ignore_kill,
            } => {
                let socket = spec
                    .args
                    .last()
                    .cloned()
                    .ok_or_else(|| "fake spawner expected socket argv".to_string())?;
                let token = spec
                    .env
                    .iter()
                    .find(|(key, _)| key == probe::HELPER_TOKEN_ENV)
                    .map(|(_, value)| value.clone())
                    .unwrap_or_default();
                let server = TestServer::start(
                    Path::new(&socket),
                    *require_token,
                    token,
                    *exit_on_shutdown,
                    *ignore_term,
                    *ignore_kill,
                )?;
                let control = server.control.clone();
                *self.state.last_control.lock().unwrap() = Some(control.clone());
                Ok(Box::new(FakeChild {
                    pid: 4242,
                    control,
                    output: CapturedOutput {
                        stdout: String::new(),
                        stderr: "goldendive-native: socket listening".into(),
                        truncated: false,
                    },
                    server: Some(server),
                }))
            }
        }
    }
}

struct Harness {
    _temp: TempDir,
    manager: HelperManager,
    auth: SharedHelperAuth,
    binary: PathBuf,
    socket: PathBuf,
    spawner: FakeSpawner,
}

fn harness(label: &str, behavior: Behavior) -> Harness {
    let temp = TempDir::new(label);
    let binary = temp.path().join("fake-goldendive");
    write_fake_binary(&binary, 0o755);
    let socket = temp.path().join("state").join("native.sock");
    let spawner = FakeSpawner::new(behavior);
    let auth = SharedHelperAuth::new();
    let manager = HelperManager::new(
        Arc::new(spawner.clone()),
        Some(binary.clone()),
        Some(socket.clone()),
        auth.clone(),
        fast_timeouts(),
    );
    Harness {
        _temp: temp,
        manager,
        auth,
        binary,
        socket,
        spawner,
    }
}

fn token_from_spec(spec: &SpawnSpec) -> String {
    spec.env
        .iter()
        .find(|(key, _)| key == probe::HELPER_TOKEN_ENV)
        .map(|(_, value)| value.clone())
        .expect("token env")
}

#[test]
fn start_spawns_safe_argv_with_env_token_and_stop_cleans_up() {
    let h = harness(
        "start-stop",
        Behavior::Healthy {
            require_token: true,
            exit_on_shutdown: true,
            ignore_term: false,
            ignore_kill: false,
        },
    );
    let status = h.manager.start(None);
    assert_eq!(status.state, "running", "status={status:?}");
    assert!(status.ok);
    assert_eq!(status.code, "started");
    assert!(status.owned_by_app);
    assert!(status.running);
    assert!(status.token_in_memory);
    assert_eq!(status.pid, Some(4242));
    assert_eq!(status.helper_version.as_deref(), Some("0.1.0"));
    assert_eq!(status.auth_required, Some(true));
    assert!(status.health.available);
    assert!(!status.simulated);
    assert_eq!(status.socket_path, h.socket.display().to_string());
    assert!(status.preflight.binary_executable);
    assert_eq!(status.preflight.tcc_note, HELPER_TCC_NOTE);

    let spawns = h.spawner.spawns();
    assert_eq!(spawns.len(), 1);
    let spec = &spawns[0];
    assert_eq!(spec.program, h.binary);
    assert_eq!(
        spec.args,
        vec![
            "--helper".to_string(),
            "--socket".to_string(),
            h.socket.display().to_string(),
        ]
    );
    assert!(!spec
        .args
        .iter()
        .any(|arg| arg == "-c" || arg.contains("/bin/sh")));
    let token = token_from_spec(spec);
    assert_eq!(token.len(), 64);
    assert!(token.chars().all(|ch| ch.is_ascii_hexdigit()));

    // Status serialization and details never contain the raw token.
    let status_json = serde_json::to_string(&status).unwrap();
    assert!(!status_json.contains(&token));
    assert!(!status.detail.contains(&token));
    assert!(status
        .output_tail
        .as_deref()
        .unwrap_or("")
        .contains("socket listening"));

    // Token is scoped to the started socket in memory.
    assert_eq!(
        h.manager.token_for_socket(&h.socket).as_deref(),
        Some(token.as_str())
    );
    assert!(h
        .manager
        .token_for_socket(Path::new("/tmp/other.sock"))
        .is_none());
    assert_eq!(h.auth.snapshot().expect("auth").token, token);

    // Single instance: second start reports already running, no duplicate spawn.
    let second = h.manager.start(None);
    assert!(second.ok);
    assert_eq!(second.code, "already_running");
    assert_eq!(second.state, "running");
    assert_eq!(h.spawner.spawn_count(), 1);

    let stopped = h.manager.stop();
    assert_eq!(stopped.state, "stopped", "stopped={stopped:?}");
    assert!(stopped.ok);
    assert_eq!(stopped.code, "stopped");
    assert!(!stopped.owned_by_app);
    assert!(!stopped.token_in_memory);
    assert!(stopped.detail.contains("shutdown"));
    assert!(h.auth.snapshot().is_none());
    assert!(!h.socket.exists());
    let control = h.spawner.control().expect("control");
    assert!(!control.terminate_called.load(Ordering::SeqCst));
    assert!(control.ops().contains(&"shutdown".to_string()));
    assert!(control.received_ops.lock().unwrap().iter().any(|req| {
        req.get("op").and_then(Value::as_str) == Some("shutdown")
            && req.get("auth").and_then(Value::as_str) == Some(token.as_str())
    }));

    let after = h.manager.status();
    assert_eq!(after.state, "unavailable");
    assert!(!after.owned_by_app);
    assert!(!after.token_in_memory);
    assert!(!after.simulated);
}

#[test]
fn start_uses_explicit_socket_argument_and_creates_0700_parent() {
    let temp = TempDir::new("explicit");
    let binary = temp.path().join("fake-goldendive");
    write_fake_binary(&binary, 0o755);
    let socket = temp.path().join("custom").join("deep").join("h.sock");
    let spawner = FakeSpawner::new(Behavior::Healthy {
        require_token: true,
        exit_on_shutdown: true,
        ignore_term: false,
        ignore_kill: false,
    });
    let auth = SharedHelperAuth::new();
    let manager = HelperManager::new(
        Arc::new(spawner.clone()),
        Some(binary),
        None,
        auth,
        fast_timeouts(),
    );
    let status = manager.start(Some(socket.to_str().unwrap()));
    assert_eq!(status.code, "started", "status={status:?}");
    assert_eq!(status.state, "running");
    assert_eq!(spawner.spawns()[0].args[2], socket.display().to_string());
    let mode = std::fs::symlink_metadata(socket.parent().unwrap())
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o700);
    assert!(manager.stop().ok);
}

#[test]
fn start_refuses_external_auth_required_helper_without_duplicate() {
    let temp = TempDir::new("external-auth");
    let binary = temp.path().join("fake-goldendive");
    write_fake_binary(&binary, 0o755);
    let socket = temp.path().join("external.sock");
    let server = TestServer::start(
        &socket,
        true,
        "external-secret-token".into(),
        false,
        false,
        false,
    )
    .expect("external server");
    let spawner = FakeSpawner::new(Behavior::Healthy {
        require_token: true,
        exit_on_shutdown: true,
        ignore_term: false,
        ignore_kill: false,
    });
    let manager = HelperManager::new(
        Arc::new(spawner.clone()),
        Some(binary),
        None,
        SharedHelperAuth::new(),
        fast_timeouts(),
    );
    let status = manager.start(Some(socket.to_str().unwrap()));
    assert!(!status.ok);
    assert_eq!(status.state, "auth_required");
    assert_eq!(status.code, "auth_failed");
    assert!(!status.owned_by_app);
    assert!(!status.token_in_memory);
    assert_eq!(spawner.spawn_count(), 0);
    assert!(status.detail.contains("GOLDENDIVE_HELPER_TOKEN"));
    assert!(!status.detail.contains("external-secret-token"));
    let healthy = probe::probe_helper_path_with_timeout(
        &socket,
        Some("external-secret-token"),
        Duration::from_millis(300),
    );
    assert!(healthy.available);
    drop(server);
}

#[test]
fn start_reports_external_healthy_helper_and_stop_never_kills_it() {
    let temp = TempDir::new("external-ok");
    let binary = temp.path().join("fake-goldendive");
    write_fake_binary(&binary, 0o755);
    let socket = temp.path().join("external.sock");
    let server = TestServer::start(&socket, false, String::new(), false, false, false)
        .expect("external server");
    let spawner = FakeSpawner::new(Behavior::Healthy {
        require_token: false,
        exit_on_shutdown: true,
        ignore_term: false,
        ignore_kill: false,
    });
    let manager = HelperManager::new(
        Arc::new(spawner.clone()),
        Some(binary),
        Some(socket.clone()),
        SharedHelperAuth::new(),
        fast_timeouts(),
    );
    let status = manager.start(None);
    assert!(status.ok);
    assert_eq!(status.state, "external");
    assert_eq!(status.code, "already_running");
    assert!(!status.owned_by_app);
    assert!(!status.token_in_memory);
    assert_eq!(spawner.spawn_count(), 0);

    let stopped = manager.stop();
    assert!(!stopped.ok);
    assert_eq!(stopped.code, "not_owned");
    assert_eq!(stopped.state, "external");
    assert!(!manager.stop_on_exit());
    let still = probe::probe_helper_path_with_timeout(&socket, None, Duration::from_millis(300));
    assert!(still.available, "external helper must not be stopped");
    drop(server);
}

#[test]
fn start_preflight_rejects_missing_and_non_executable_binary() {
    let temp = TempDir::new("preflight");
    let socket = temp.path().join("state").join("native.sock");
    let spawner = FakeSpawner::new(Behavior::Healthy {
        require_token: false,
        exit_on_shutdown: true,
        ignore_term: false,
        ignore_kill: false,
    });
    let missing = temp.path().join("missing-goldendive");
    let manager = HelperManager::new(
        Arc::new(spawner.clone()),
        Some(missing),
        Some(socket.clone()),
        SharedHelperAuth::new(),
        fast_timeouts(),
    );
    let status = manager.start(None);
    assert!(!status.ok);
    assert_eq!(status.state, "error");
    assert_eq!(status.code, "preflight_failed");
    assert!(!status.preflight.binary_exists);
    assert!(!status.preflight.issues.is_empty());
    assert_eq!(spawner.spawn_count(), 0);

    let non_exec = temp.path().join("non-exec");
    write_fake_binary(&non_exec, 0o644);
    let manager = HelperManager::new(
        Arc::new(spawner.clone()),
        Some(non_exec),
        Some(socket),
        SharedHelperAuth::new(),
        fast_timeouts(),
    );
    let status = manager.start(None);
    assert_eq!(status.code, "preflight_failed");
    assert!(status.preflight.binary_exists);
    assert!(!status.preflight.binary_executable);
    assert_eq!(spawner.spawn_count(), 0);

    let parts = preflight_parts(Path::new("/tmp/x"), false, false, None);
    assert!(!parts.binary_exists);
    assert_eq!(parts.tcc_note, HELPER_TCC_NOTE);
    assert!(parts.tcc_note.contains("TCC"));
    assert!(parts.tcc_note.contains("never runs tccutil"));
}

#[test]
fn start_spawn_failure_reports_structured_error_and_clean_state() {
    let h = harness(
        "spawn-fail",
        Behavior::FailSpawn("spawn /fake: permission denied".into()),
    );
    let status = h.manager.start(None);
    assert!(!status.ok);
    assert_eq!(status.state, "error");
    assert_eq!(status.code, "spawn_failed");
    assert!(!status.owned_by_app);
    assert!(!status.token_in_memory);
    assert!(h.auth.snapshot().is_none());
    assert!(!h.socket.exists());
    let control = h.spawner.control();
    assert!(control.is_none());
}

#[test]
fn start_early_exit_reports_bounded_output_with_token_redacted() {
    let h = harness("early-exit", Behavior::ExitEarly);
    let status = h.manager.start(None);
    assert!(!status.ok);
    assert_eq!(status.state, "error");
    assert_eq!(status.code, "helper_exited");
    let spawns = h.spawner.spawns();
    let token = token_from_spec(&spawns[0]);
    let tail = status.output_tail.as_deref().unwrap_or("");
    assert!(tail.contains("[REDACTED]"), "tail={tail}");
    assert!(!tail.contains(&token));
    let json = serde_json::to_string(&status).unwrap();
    assert!(!json.contains(&token));
    assert!(h.auth.snapshot().is_none());
    assert!(!h.socket.exists());
}

#[test]
fn start_timeout_terminates_child_and_cleans_up() {
    let h = harness(
        "timeout",
        Behavior::NeverBind {
            ignore_term: false,
            ignore_kill: false,
        },
    );
    let status = h.manager.start(None);
    assert!(!status.ok);
    assert_eq!(status.state, "error");
    assert_eq!(status.code, "helper_start_timeout");
    assert!(!status.token_in_memory);
    assert!(h.auth.snapshot().is_none());
    assert!(!h.socket.exists());
    let control = h.spawner.control().expect("control");
    assert!(control.terminate_called.load(Ordering::SeqCst));
    assert!(control.exited.load(Ordering::SeqCst));
    let status_json = serde_json::to_string(&status).unwrap();
    let token = token_from_spec(&h.spawner.spawns()[0]);
    assert!(!status_json.contains(&token));
}

#[test]
fn stop_falls_back_to_sigterm_when_graceful_shutdown_does_not_exit() {
    let h = harness(
        "sigterm",
        Behavior::Healthy {
            require_token: true,
            exit_on_shutdown: false,
            ignore_term: false,
            ignore_kill: false,
        },
    );
    assert_eq!(h.manager.start(None).code, "started");
    let stopped = h.manager.stop();
    assert!(stopped.ok, "stopped={stopped:?}");
    assert_eq!(stopped.code, "stopped");
    assert!(
        stopped.detail.contains("SIGTERM"),
        "detail={}",
        stopped.detail
    );
    let control = h.spawner.control().expect("control");
    assert!(control.terminate_called.load(Ordering::SeqCst));
    assert!(!control.kill_called.load(Ordering::SeqCst));
    assert!(h.auth.snapshot().is_none());
    assert!(!h.socket.exists());
}

#[test]
fn stop_falls_back_to_sigkill_and_times_out_honestly() {
    let h = harness(
        "sigkill",
        Behavior::Healthy {
            require_token: true,
            exit_on_shutdown: false,
            ignore_term: true,
            ignore_kill: false,
        },
    );
    assert_eq!(h.manager.start(None).code, "started");
    let stopped = h.manager.stop();
    assert!(stopped.ok, "stopped={stopped:?}");
    assert!(
        stopped.detail.contains("SIGKILL"),
        "detail={}",
        stopped.detail
    );
    let control = h.spawner.control().expect("control");
    assert!(control.terminate_called.load(Ordering::SeqCst));
    assert!(control.kill_called.load(Ordering::SeqCst));

    let h2 = harness(
        "stop-timeout",
        Behavior::Healthy {
            require_token: true,
            exit_on_shutdown: false,
            ignore_term: true,
            ignore_kill: true,
        },
    );
    assert_eq!(h2.manager.start(None).code, "started");
    let stopped = h2.manager.stop();
    assert!(!stopped.ok);
    assert_eq!(stopped.code, "stop_timeout");
    assert!(stopped.owned_by_app);
    assert!(stopped.token_in_memory);
    assert!(h2.auth.has_token());
}

#[test]
fn stop_without_owned_helper_is_idempotent_stopped() {
    let h = harness(
        "no-owned",
        Behavior::Healthy {
            require_token: false,
            exit_on_shutdown: true,
            ignore_term: false,
            ignore_kill: false,
        },
    );
    let status = h.manager.stop();
    assert!(status.ok);
    assert_eq!(status.code, "not_running");
    assert_eq!(status.state, "stopped");
    assert!(status.socket_path.contains("native.sock"));
}

#[test]
fn status_reaps_exited_owned_helper_and_clears_token() {
    let h = harness(
        "reap",
        Behavior::Healthy {
            require_token: true,
            exit_on_shutdown: false,
            ignore_term: false,
            ignore_kill: false,
        },
    );
    assert_eq!(h.manager.start(None).code, "started");
    let control = h.spawner.control().expect("control");
    control.mark_exit(2);
    let status = h.manager.status();
    assert_eq!(status.state, "unavailable", "status={status:?}");
    assert!(!status.owned_by_app);
    assert!(!status.token_in_memory);
    assert!(h.auth.snapshot().is_none());
    assert!(status
        .last_error
        .as_deref()
        .unwrap_or("")
        .contains("exit code 2"));
    assert!(!h.spawner.spawns()[0].args.is_empty());
}

#[test]
fn stop_on_exit_stops_owned_helper_and_reports_true() {
    let h = harness(
        "exit-owned",
        Behavior::Healthy {
            require_token: true,
            exit_on_shutdown: true,
            ignore_term: false,
            ignore_kill: false,
        },
    );
    assert_eq!(h.manager.start(None).code, "started");
    assert!(h.manager.stop_on_exit());
    assert!(h.auth.snapshot().is_none());
    assert!(!h.socket.exists());
    assert_eq!(h.manager.status().state, "unavailable");
    assert!(!h.manager.stop_on_exit());
}

#[test]
fn status_reports_external_auth_required_and_probe_scopes_in_memory_token() {
    let temp = TempDir::new("external-status");
    let binary = temp.path().join("fake-goldendive");
    write_fake_binary(&binary, 0o755);
    let socket = temp.path().join("external.sock");
    let server = TestServer::start(
        &socket,
        true,
        "external-secret-token".into(),
        false,
        false,
        false,
    )
    .expect("external server");
    let spawner = FakeSpawner::new(Behavior::Healthy {
        require_token: false,
        exit_on_shutdown: true,
        ignore_term: false,
        ignore_kill: false,
    });
    let manager = HelperManager::new(
        Arc::new(spawner.clone()),
        Some(binary),
        Some(socket.clone()),
        SharedHelperAuth::new(),
        fast_timeouts(),
    );
    let status = manager.status();
    assert_eq!(status.state, "auth_required", "status={status:?}");
    assert!(!status.ok);
    assert_eq!(status.code, "auth_failed");
    assert!(!status.owned_by_app);
    assert!(!status.token_in_memory);
    assert!(status.detail.contains("GOLDENDIVE_HELPER_TOKEN"));
    let stopped = manager.stop();
    assert!(!stopped.ok);
    assert_eq!(stopped.code, "not_owned");
    drop(server);

    // Owned helper: in-memory auth only applies to its exact socket path.
    let h = harness(
        "probe-scope",
        Behavior::Healthy {
            require_token: true,
            exit_on_shutdown: true,
            ignore_term: false,
            ignore_kill: false,
        },
    );
    let started = h.manager.start(None);
    assert_eq!(started.code, "started", "started={started:?}");
    let token = token_from_spec(&h.spawner.spawns()[0]);
    let matched = probe::helper_health_snapshot_with_auth(
        Some(h.socket.to_str().unwrap()),
        Some((h.socket.as_path(), token.as_str())),
    );
    assert!(matched.available, "matched={matched:?}");
    let mismatched = probe::helper_health_snapshot_with_auth(
        Some(h.socket.to_str().unwrap()),
        Some((Path::new("/tmp/other.sock"), token.as_str())),
    );
    assert_eq!(mismatched.code, "auth_failed");
    assert!(!matched.detail.contains(&token));
    assert!(!mismatched.detail.contains(&token));
    assert!(h.manager.stop().ok);
}

#[test]
fn session_service_uses_in_memory_token_after_start() {
    use crate::session::{SessionService, SubmitTaskRequest};
    let h = harness(
        "session-auth",
        Behavior::Healthy {
            require_token: true,
            exit_on_shutdown: true,
            ignore_term: false,
            ignore_kill: false,
        },
    );
    let service = SessionService::from_environment_with_auth(h.auth.clone());
    let started = h.manager.start(None);
    assert_eq!(started.code, "started", "started={started:?}");
    let status = service.session_status();
    assert_eq!(status.state, "ready", "status={status:?}");
    assert!(status.helper_available);
    assert!(status.helper.available);
    assert_eq!(status.socket_path, h.socket.display().to_string());
    let task = service
        .submit_task(SubmitTaskRequest {
            instruction: "click 10 20\ntype \"hello\"".into(),
            apps: Some(vec!["Safari".into()]),
            mode: Some("background".into()),
            ..SubmitTaskRequest::default()
        })
        .expect("background task through in-memory auth");
    assert_eq!(task.status, crate::session::TaskState::Done);
    let control = h.spawner.control().expect("control");
    let requests = control.received_ops.lock().unwrap().clone();
    let token = token_from_spec(&h.spawner.spawns()[0]);
    assert!(requests
        .iter()
        .filter(|req| matches!(
            req.get("op").and_then(Value::as_str),
            Some("health" | "click" | "type" | "reset")
        ))
        .all(|req| req.get("auth").and_then(Value::as_str) == Some(token.as_str())));
    assert!(requests
        .iter()
        .any(|req| req.get("op").and_then(Value::as_str) == Some("reset")));
    assert!(h.manager.stop().ok);
    assert!(h.auth.snapshot().is_none());
}

#[test]
fn resolve_helper_binary_prefers_bundled_sidecar_and_respects_overrides() {
    let temp = TempDir::new("resolve-bundled");
    let macos = temp.path().join("Contents").join("MacOS");
    std::fs::create_dir_all(&macos).unwrap();
    let current = macos.join("goldendive-desktop");
    write_fake_binary(&current, 0o755);

    // Single-binary app: no sidecar beside the executable -> use current_exe.
    assert_eq!(
        resolve_helper_binary(None, None, Some(&current)).unwrap(),
        current
    );

    let sidecar = macos.join("goldendive-helper");
    write_fake_binary(&sidecar, 0o755);
    assert_eq!(
        resolve_helper_binary(None, None, Some(&current)).unwrap(),
        sidecar
    );

    let env_helper = temp.path().join("env-helper");
    write_fake_binary(&env_helper, 0o755);
    assert_eq!(
        resolve_helper_binary(None, Some(env_helper.to_str().unwrap()), Some(&current)).unwrap(),
        env_helper
    );

    let override_helper = temp.path().join("override-helper");
    write_fake_binary(&override_helper, 0o755);
    assert_eq!(
        resolve_helper_binary(
            Some(&override_helper),
            Some(env_helper.to_str().unwrap()),
            Some(&current),
        )
        .unwrap(),
        override_helper
    );
}

#[test]
fn resolve_helper_binary_accepts_capitalized_sidecar_and_ignores_directories() {
    let temp = TempDir::new("resolve-capitalized");
    let macos = temp.path().join("Contents").join("MacOS");
    std::fs::create_dir_all(&macos).unwrap();
    let current = macos.join("goldendive-desktop");
    write_fake_binary(&current, 0o755);
    // A directory or non-executable file named like the preferred sidecar must not win.
    std::fs::create_dir_all(macos.join("goldendive-helper")).unwrap();
    let capitalized = macos.join("GoldendiveHelper");
    write_fake_binary(&capitalized, 0o755);
    assert_eq!(
        resolve_helper_binary(None, Some("   "), Some(&current)).unwrap(),
        capitalized
    );

    std::fs::remove_dir_all(macos.join("goldendive-helper")).unwrap();
    write_fake_binary(&macos.join("goldendive-helper"), 0o644);
    assert_eq!(
        resolve_helper_binary(None, None, Some(&current)).unwrap(),
        capitalized
    );
}

#[test]
fn resolve_helper_binary_rejects_symlinked_sidecar() {
    let temp = TempDir::new("resolve-symlink");
    let macos = temp.path().join("Contents").join("MacOS");
    std::fs::create_dir_all(&macos).unwrap();
    let current = macos.join("goldendive-desktop");
    write_fake_binary(&current, 0o755);
    let target = temp.path().join("outside-helper");
    write_fake_binary(&target, 0o755);
    std::os::unix::fs::symlink(&target, macos.join("goldendive-helper")).unwrap();

    assert_eq!(
        resolve_helper_binary(None, None, Some(&current)).unwrap(),
        current
    );
}

#[test]
fn resolve_helper_binary_reports_missing_current_exe_without_candidates() {
    let error = resolve_helper_binary(None, None, None).unwrap_err();
    assert_eq!(error, "current executable unavailable");
}
