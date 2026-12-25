//! Lifecycle status composition helpers and owned-helper reaping.

use super::preflight::sanitize_output;
use super::*;

impl HelperManager {
    pub(super) fn owned_snapshot(&self) -> Option<OwnedSnapshot> {
        let state = self.state.lock().ok()?;
        let owned = state.owned.as_ref()?;
        Some(OwnedSnapshot {
            token: owned.token.clone(),
            socket_path: owned.socket_path.clone(),
            pid: owned.child.pid(),
            started_at_ms: owned.started_at_ms,
            output: owned.child.output(),
        })
    }

    pub(super) fn reap_owned(&self) -> Option<String> {
        let exited = {
            let mut state = self.lock_state();
            match state.owned.as_mut() {
                Some(owned) => match owned.child.try_wait() {
                    Ok(Some(status)) => Some(status),
                    _ => None,
                },
                None => None,
            }
        }?;
        let owned = self.lock_state().owned.take()?;
        let tail = sanitize_output(owned.child.output(), &owned.token);
        let mut note = format!("helper process exited ({})", exited.describe());
        if !tail.is_empty() {
            note.push_str(": ");
            note.push_str(&tail);
        }
        if let Ok(mut state) = self.state.lock() {
            state.last_error = Some(note.clone());
            state.starting = false;
        }
        self.auth.clear();
        remove_socket_if_owned(&owned.socket_path, owned.socket_identity);
        Some(note)
    }

    pub(super) fn cleanup_socket_after_failure(
        &self,
        socket_path: &Path,
        preexisting: Option<SocketIdentity>,
    ) {
        if let ExistingSocket::Valid(current) = inspect_existing_socket(socket_path) {
            if preexisting != Some(current) {
                remove_socket_if_owned(socket_path, Some(current));
            }
        }
    }

    pub(super) fn owned_status(
        &self,
        snapshot: &OwnedSnapshot,
        health: HelperHealth,
        preflight: HelperPreflight,
        code: &str,
        detail: String,
    ) -> HelperLifecycleStatus {
        let output_tail = {
            let text = sanitize_output(snapshot.output.clone(), &snapshot.token);
            (!text.is_empty()).then_some(text)
        };
        let last_error = self.lock_state().last_error.clone();
        HelperLifecycleStatus {
            state: "running".into(),
            ok: health.available,
            code: code.into(),
            detail,
            simulated: false,
            live_probe: health.live_probe,
            owned_by_app: true,
            running: true,
            socket_path: snapshot.socket_path.display().to_string(),
            pid: Some(snapshot.pid),
            started_at_ms: Some(snapshot.started_at_ms),
            token_in_memory: self.auth.has_token(),
            auth_required: health.auth_required,
            helper_version: health.helper_version.clone(),
            health,
            preflight,
            output_tail,
            last_error,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn external_status(
        &self,
        socket_display: &str,
        health: HelperHealth,
        preflight: HelperPreflight,
        ok: bool,
        code: impl Into<String>,
        detail: String,
    ) -> HelperLifecycleStatus {
        let mut state = "unavailable";
        if health.available {
            state = "external";
        } else if health.code == "auth_failed" {
            state = "auth_required";
        } else if health.state == "degraded" {
            state = "degraded";
        }
        let last_error = self.lock_state().last_error.clone();
        HelperLifecycleStatus {
            state: state.into(),
            ok,
            code: code.into(),
            detail,
            simulated: false,
            live_probe: health.live_probe,
            owned_by_app: false,
            running: health.available || health.code == "auth_failed",
            socket_path: socket_display.to_string(),
            pid: health.pid.and_then(|pid| u32::try_from(pid).ok()),
            started_at_ms: None,
            token_in_memory: false,
            auth_required: health.auth_required,
            helper_version: health.helper_version.clone(),
            health,
            preflight,
            output_tail: None,
            last_error,
        }
    }

    pub(super) fn offline_health(&self, code: &str, detail: &str, socket: &str) -> HelperHealth {
        probe::helper_unavailable(code, detail, socket, false)
    }

    pub(super) fn failure_status(
        &self,
        code: &str,
        detail: String,
        socket_display: &str,
        health: HelperHealth,
        preflight: HelperPreflight,
        _cleanup: Option<(&Path, Option<SocketIdentity>)>,
    ) -> HelperLifecycleStatus {
        let detail = redact_token(&detail, "");
        let last_error = self
            .lock_state()
            .last_error
            .clone()
            .or_else(|| Some(detail.clone()));
        if let Ok(mut state) = self.state.lock() {
            state.last_error = Some(detail.clone());
        }
        HelperLifecycleStatus {
            state: "error".into(),
            ok: false,
            code: code.into(),
            detail,
            simulated: false,
            live_probe: health.live_probe,
            owned_by_app: false,
            running: false,
            socket_path: socket_display.to_string(),
            pid: None,
            started_at_ms: None,
            token_in_memory: false,
            auth_required: health.auth_required,
            helper_version: health.helper_version.clone(),
            health,
            preflight,
            output_tail: None,
            last_error,
        }
    }
}
