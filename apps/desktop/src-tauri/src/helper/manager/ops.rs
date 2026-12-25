//! Explicit helper start: preflight, safe spawn, readiness wait, cleanup.

use super::preflight::{cleanup_child, now_ms, sanitize_output};
use super::*;

impl HelperManager {
    /// Tauri command core: start the helper unless one is already running.
    pub fn start(&self, socket_path_arg: Option<&str>) -> HelperLifecycleStatus {
        let _op = self.lock_op();
        let preflight = self.preflight();
        let socket_display = self
            .resolve_socket(socket_path_arg)
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        if !preflight.binary_exists || !preflight.binary_executable {
            let detail = preflight
                .issues
                .first()
                .cloned()
                .unwrap_or_else(|| "helper binary preflight failed".into());
            let health = self.offline_health("preflight_failed", &detail, &socket_display);
            return self.failure_status(
                "preflight_failed",
                detail,
                &socket_display,
                health,
                preflight,
                None,
            );
        }
        let socket_path = match self.resolve_socket(socket_path_arg) {
            Ok(path) => path,
            Err((code, detail)) => {
                let health = self.offline_health(code, &detail, &socket_display);
                return self.failure_status(code, detail, &socket_display, health, preflight, None);
            }
        };
        let socket_display = socket_path.display().to_string();

        // Single instance: if this app already owns a live helper, report it.
        self.reap_owned();
        let owned_snapshot = self.owned_snapshot();
        if let Some(snapshot) = owned_snapshot {
            let health = probe::probe_helper_path_with_timeout(
                &snapshot.socket_path,
                Some(&snapshot.token),
                self.timeouts.probe,
            );
            let mut status = self.owned_status(
                &snapshot,
                health,
                preflight,
                "already_running",
                format!(
                    "helper is already running (started by this app, pid={}) at {}; not starting a duplicate",
                    snapshot.pid,
                    snapshot.socket_path.display()
                ),
            );
            status.ok = true;
            return status;
        }

        if let Err((code, detail)) = prepare_socket_dir(&socket_path) {
            let health = self.offline_health(code, &detail, &socket_display);
            return self.failure_status(code, detail, &socket_display, health, preflight, None);
        }

        let preexisting = match inspect_existing_socket(&socket_path) {
            ExistingSocket::Missing => None,
            ExistingSocket::Invalid { code, detail } => {
                let health = self.offline_health(code, &detail, &socket_display);
                return self.failure_status(code, detail, &socket_display, health, preflight, None);
            }
            ExistingSocket::Valid(identity) => {
                let env_token = probe::env_helper_token();
                let health = probe::probe_helper_path_with_timeout(
                    &socket_path,
                    env_token.as_deref(),
                    self.timeouts.probe,
                );
                if health.available {
                    return self.external_status(
                        &socket_display,
                        health,
                        preflight,
                        true,
                        "already_running",
                        format!(
                            "helper already running at {} (external process; not started by this app). Not starting a duplicate.",
                            socket_path.display()
                        ),
                    );
                }
                if health.code == "auth_failed" || health.state == "degraded" {
                    return self.external_status(
                        &socket_display,
                        health,
                        preflight,
                        false,
                        "auth_failed".to_string(),
                        format!(
                            "an external helper at {} requires an auth token that is not held by this app; refusing to start a duplicate or replace it. Provide GOLDENDIVE_HELPER_TOKEN or stop the external helper manually.",
                            socket_path.display()
                        ),
                    );
                }
                if matches!(health.code.as_str(), "timeout" | "malformed_reply") {
                    let code = health.code.clone();
                    let detail = format!(
                        "existing socket at {} is present but did not answer a valid health check ({}); refusing to start a duplicate or replace it.",
                        socket_path.display(),
                        code
                    );
                    return self.external_status(
                        &socket_display,
                        health,
                        preflight,
                        false,
                        code,
                        detail,
                    );
                }
                // A valid owner-only socket that refuses connections is stale;
                // the helper removes stale sockets itself after taking its lock.
                Some(identity)
            }
        };

        let token = match generate_token() {
            Ok(token) => token,
            Err(error) => {
                let health = self.offline_health("token_unavailable", &error, &socket_display);
                return self.failure_status(
                    "token_unavailable",
                    error,
                    &socket_display,
                    health,
                    preflight,
                    None,
                );
            }
        };
        let binary_path = match self.resolve_binary() {
            Ok(path) => path,
            Err(error) => {
                let health = self.offline_health("preflight_failed", &error, &socket_display);
                return self.failure_status(
                    "preflight_failed",
                    error,
                    &socket_display,
                    health,
                    preflight,
                    None,
                );
            }
        };
        let spec = SpawnSpec {
            program: binary_path.clone(),
            args: vec![
                "--helper".to_string(),
                "--socket".to_string(),
                socket_display.clone(),
            ],
            env: vec![(probe::HELPER_TOKEN_ENV.to_string(), token.clone())],
        };
        let mut child = match self.spawner.spawn(&spec) {
            Ok(child) => child,
            Err(error) => {
                let error = redact_token(&error, &token);
                let health = self.offline_health("spawn_failed", &error, &socket_display);
                return self.failure_status(
                    "spawn_failed",
                    error,
                    &socket_display,
                    health,
                    preflight,
                    Some((&socket_path, preexisting)),
                );
            }
        };
        if let Ok(mut state) = self.state.lock() {
            state.starting = true;
        }

        let deadline = Instant::now() + self.timeouts.start;
        let mut last_health: Option<HelperHealth> = None;
        let ready = loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let tail = sanitize_output(child.output(), &token);
                    break Err((
                        "helper_exited",
                        format!(
                            "helper exited before becoming ready ({})",
                            status.describe()
                        ),
                        Some(tail),
                        last_health.take(),
                    ));
                }
                Ok(None) => {}
                Err(error) => {
                    break Err(("process_wait_failed", error, None, last_health.take()));
                }
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                let tail = sanitize_output(child.output(), &token);
                break Err((
                    "helper_start_timeout",
                    format!(
                        "helper did not become ready at {} within {} ms",
                        socket_path.display(),
                        self.timeouts.start.as_millis()
                    ),
                    Some(tail),
                    last_health.take(),
                ));
            }
            let health = probe::probe_helper_path_with_timeout(
                &socket_path,
                Some(&token),
                remaining.min(self.timeouts.probe),
            );
            if health.available {
                break Ok(health);
            }
            if Instant::now() >= deadline {
                let tail = sanitize_output(child.output(), &token);
                break Err((
                    "helper_start_timeout",
                    format!(
                        "helper did not become ready at {} within {} ms",
                        socket_path.display(),
                        self.timeouts.start.as_millis()
                    ),
                    Some(tail),
                    Some(health),
                ));
            }
            last_health = Some(health);
            let sleep_for = self
                .timeouts
                .poll
                .min(deadline.saturating_duration_since(Instant::now()));
            if !sleep_for.is_zero() {
                std::thread::sleep(sleep_for);
            }
        };

        match ready {
            Ok(health) => {
                let identity = match inspect_existing_socket(&socket_path) {
                    ExistingSocket::Valid(identity) => Some(identity),
                    _ => None,
                };
                let started_at_ms = now_ms();
                let pid = child.pid();
                let snapshot = OwnedSnapshot {
                    token: token.clone(),
                    socket_path: socket_path.clone(),
                    pid,
                    started_at_ms,
                    output: child.output(),
                };
                {
                    let mut state = self.lock_state();
                    state.owned = Some(OwnedHelper {
                        child,
                        token: token.clone(),
                        socket_path: socket_path.clone(),
                        socket_identity: identity,
                        started_at_ms,
                    });
                    state.starting = false;
                    state.last_error = None;
                }
                self.auth.set(socket_path, token);
                let mut status = self.owned_status(
                    &snapshot,
                    health,
                    preflight,
                    "started",
                    format!(
                        "helper started by this app (pid={pid}) at {}",
                        snapshot.socket_path.display()
                    ),
                );
                status.ok = true;
                status
            }
            Err((code, detail, output_tail, health)) => {
                cleanup_child(&mut child, &self.timeouts);
                let tail = output_tail.or_else(|| {
                    let sanitized = sanitize_output(child.output(), &token);
                    (!sanitized.is_empty()).then_some(sanitized)
                });
                self.cleanup_socket_after_failure(&socket_path, preexisting);
                self.auth.clear();
                if let Ok(mut state) = self.state.lock() {
                    state.starting = false;
                }
                let health =
                    health.unwrap_or_else(|| self.offline_health(code, &detail, &socket_display));
                let mut status =
                    self.failure_status(code, detail, &socket_display, health, preflight, None);
                status.output_tail = tail;
                status
            }
        }
    }
}
