//! Helper status probing and bounded stop semantics (owned helpers only).

use super::preflight::{sanitize_output, wait_for_exit};
use super::*;

impl HelperManager {
    pub fn status(&self) -> HelperLifecycleStatus {
        self.reap_owned();
        let preflight = self.preflight();
        if let Some(snapshot) = self.owned_snapshot() {
            let health = probe::probe_helper_path_with_timeout(
                &snapshot.socket_path,
                Some(&snapshot.token),
                self.timeouts.probe,
            );
            let (code, detail) = if health.available {
                (
                    "ok".to_string(),
                    format!(
                        "helper started by this app is healthy (pid={}) at {}",
                        snapshot.pid,
                        snapshot.socket_path.display()
                    ),
                )
            } else {
                (
                    health.code.clone(),
                    format!(
                        "helper process pid={} is running but its health probe failed ({}): {}",
                        snapshot.pid, health.code, health.detail
                    ),
                )
            };
            let mut status = self.owned_status(&snapshot, health.clone(), preflight, &code, detail);
            status.ok = health.available;
            status.token_in_memory = self.auth.has_token();
            status.state = if health.available {
                "running".into()
            } else {
                "degraded".into()
            };
            return status;
        }
        let socket_path = match self.resolve_socket(None) {
            Ok(path) => path,
            Err((code, detail)) => {
                let health = self.offline_health(code, &detail, "");
                let mut status = self.failure_status(code, detail, "", health, preflight, None);
                status.state = "unavailable".into();
                return status;
            }
        };
        let socket_display = socket_path.display().to_string();
        let env_token = probe::env_helper_token();
        let health = probe::probe_helper_path_with_timeout(
            &socket_path,
            env_token.as_deref(),
            self.timeouts.probe,
        );
        let socket_valid = matches!(
            inspect_existing_socket(&socket_path),
            ExistingSocket::Valid(_)
        );
        if health.available {
            let mut status = self.external_status(
                &socket_display,
                health,
                preflight,
                true,
                "external".to_string(),
                format!(
                    "external helper running at {} (not started by this app; token not held in memory)",
                    socket_path.display()
                ),
            );
            status.ok = true;
            return status;
        }
        if health.code == "auth_failed" || (health.state == "degraded" && health.code != "ok") {
            let detail = if health.code == "auth_failed" {
                format!(
                    "external helper at {} requires an auth token that is not held by this app; set GOLDENDIVE_HELPER_TOKEN or use Start/Stop explicitly",
                    socket_path.display()
                )
            } else {
                format!(
                    "helper socket at {} rejected health ({}): {}",
                    socket_path.display(),
                    health.code,
                    health.detail
                )
            };
            let code = if health.code == "auth_failed" {
                "auth_failed".to_string()
            } else {
                health.code.clone()
            };
            return self.external_status(&socket_display, health, preflight, false, code, detail);
        }
        let code = health.code.clone();
        let mut status = self.external_status(
            &socket_display,
            health.clone(),
            preflight,
            false,
            code,
            format!(
                "helper is not running at {} ({})",
                socket_path.display(),
                health.code
            ),
        );
        status.state =
            if socket_valid && matches!(health.code.as_str(), "timeout" | "malformed_reply") {
                "degraded".into()
            } else if matches!(health.code.as_str(), "invalid_socket" | "insecure_socket") {
                "error".into()
            } else {
                "unavailable".into()
            };
        status.running =
            socket_valid && matches!(health.code.as_str(), "timeout" | "malformed_reply");
        status
    }

    /// Tauri command core: stop only a helper started by this app.
    pub fn stop(&self) -> HelperLifecycleStatus {
        let _op = self.lock_op();
        let owned = self.lock_state().owned.take();
        let Some(mut owned) = owned else {
            let mut status = self.status();
            if matches!(status.state.as_str(), "external" | "auth_required") {
                status.ok = false;
                status.code = "not_owned".into();
                status.detail = format!(
                    "helper at {} was not started by this app; refusing to stop an external process",
                    status.socket_path
                );
            } else {
                status.ok = true;
                status.code = "not_running".into();
                if status.state == "unavailable" {
                    status.state = "stopped".into();
                }
                status.detail = format!(
                    "no helper started by this app is running ({})",
                    status.socket_path
                );
            }
            return status;
        };
        let preflight = self.preflight();
        let socket_path = owned.socket_path.clone();
        let socket_display = socket_path.display().to_string();
        let token = owned.token.clone();

        let already = matches!(owned.child.try_wait(), Ok(Some(_)));
        let mut method = "already_exited";
        let mut exit_status: Option<ProcessStatus> = None;
        if already {
            exit_status = owned.child.try_wait().ok().flatten();
        } else {
            let mut exited = false;
            if shutdown_helper(&socket_path, &token, self.timeouts.shutdown_request).is_ok() {
                match wait_for_exit(
                    owned.child.as_mut(),
                    self.timeouts.shutdown_grace,
                    self.timeouts.poll,
                ) {
                    Ok(Some(status)) => {
                        exited = true;
                        exit_status = Some(status);
                        method = "shutdown";
                    }
                    Ok(None) => {}
                    Err(_) => {}
                }
            }
            if !exited {
                let _ = owned.child.terminate();
                if let Ok(Some(status)) = wait_for_exit(
                    owned.child.as_mut(),
                    self.timeouts.term_grace,
                    self.timeouts.poll,
                ) {
                    exited = true;
                    exit_status = Some(status);
                    method = "SIGTERM";
                }
            }
            if !exited {
                let _ = owned.child.kill();
                if let Ok(Some(status)) = wait_for_exit(
                    owned.child.as_mut(),
                    self.timeouts.kill_grace,
                    self.timeouts.poll,
                ) {
                    exited = true;
                    exit_status = Some(status);
                    method = "SIGKILL";
                }
            }
            if !exited {
                // Keep ownership/token so the caller can retry; never claim success.
                if let Ok(mut state) = self.state.lock() {
                    state.owned = Some(owned);
                }
                let mut status = self.status();
                status.ok = false;
                status.code = "stop_timeout".into();
                status.detail = format!(
                    "helper at {} did not exit after shutdown/SIGTERM/SIGKILL within bounded timeouts",
                    socket_path.display()
                );
                return status;
            }
        }
        let tail = sanitize_output(owned.child.output(), &owned.token);
        remove_socket_if_owned(&socket_path, owned.socket_identity);
        self.auth.clear();
        if let Ok(mut state) = self.state.lock() {
            state.last_error = Some(format!(
                "helper stopped via {method} ({})",
                exit_status
                    .as_ref()
                    .map(ProcessStatus::describe)
                    .unwrap_or_else(|| "no status".into())
            ));
        }
        let mut status = self.status();
        status.state = "stopped".into();
        status.ok = true;
        status.code = "stopped".into();
        status.detail = format!(
            "helper started by this app stopped via {method} at {}; socket/state cleaned up",
            socket_path.display()
        );
        status.preflight = preflight;
        status.owned_by_app = false;
        status.running = false;
        status.token_in_memory = false;
        status.pid = None;
        status.started_at_ms = None;
        if !tail.is_empty() {
            status.output_tail = Some(tail);
        }
        status.health =
            self.offline_health("stopped", "helper stopped by this app", &socket_display);
        status.live_probe = false;
        status
    }

    /// App-exit hook: stop only a helper started by this app.
    pub fn stop_on_exit(&self) -> bool {
        let has_owned = self.lock_state().owned.is_some();
        if !has_owned {
            return false;
        }
        let _ = self.stop();
        true
    }
}
