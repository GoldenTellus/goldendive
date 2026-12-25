//! Backend status composition for the desktop shell.
//!
//! `backend_status` combines real compile-time metadata with the read-only
//! helper/relay socket probes. Probe results are live-or-unavailable: a missing
//! or refused socket is reported with `available:false` and a `code`, never as
//! a simulated success. The session lifecycle remains a documented stub until
//! the session backend is wired.

use std::path::Path;
use std::sync::Arc;

use serde::Serialize;
use tauri::State;

use crate::helper::HelperManager;
use crate::probe::{self, HelperHealth, RelayState};

pub const WIRING_DETAIL: &str =
    "Real helper/relay Unix-socket probes plus an in-process session service: gd-mcp ControlPlane /agent/task + LiveRuntimeBackend over the helper socket (deterministic line-DSL planner; optional model planner when provider config + key exist). Dry-run is the default; background is explicit; drive requires explicit consent + confirmation. Helper start/stop are explicit lifecycle commands with an in-memory auth token; BYOK config edits config.json via gd-config.";
pub const SESSION_READY_DETAIL: &str =
    "Session service ready: helper socket available. Use session_status/submit_task; dry-run does not dispatch OS input, background requires explicit mode, drive requires explicit consent + confirmation.";
pub const SESSION_UNAVAILABLE_DETAIL: &str =
    "Session service wired but the helper socket is unavailable; submit_task returns a structured 503 helper error instead of simulating success.";
pub const SESSION_UNSUPPORTED_DETAIL: &str =
    "Session service is Unix helper-socket only; helper probing/submission is unsupported on this platform.";

pub const COMMANDS: [&str; 23] = [
    "backend_status",
    "app_version",
    "helper_health",
    "relay_state",
    "permission_status",
    "panel_specs",
    "panel_state",
    "open_panel",
    "close_panel",
    "hide_panels",
    "set_panel_click_through",
    "session_status",
    "submit_task",
    "approve_task",
    "stop_task",
    "task_status",
    "task_history",
    "list_pending_approval",
    "helper_start",
    "helper_stop",
    "helper_status",
    "provider_config_get",
    "provider_config_save",
];

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SessionStatus {
    pub state: &'static str,
    pub simulated: bool,
    pub detail: &'static str,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackendStatus {
    pub app_name: &'static str,
    pub version: &'static str,
    pub build_profile: &'static str,
    pub platform: &'static str,
    pub arch: &'static str,
    /// False for the Tauri payload: metadata is real and helper/relay are real
    /// probes (even when their sockets are unavailable).
    pub simulated: bool,
    /// True when at least one real socket probe was attempted.
    pub live_probe: bool,
    pub backend_wiring: &'static str,
    pub session: SessionStatus,
    pub helper: HelperHealth,
    pub relay: RelayState,
    pub commands: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppVersionInfo {
    pub name: &'static str,
    pub version: &'static str,
    pub tauri_version: &'static str,
    pub build_profile: &'static str,
}

pub fn build_profile() -> &'static str {
    if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    }
}

/// Compose a status payload from real compile metadata and probe results.
pub fn status_snapshot_from(helper: HelperHealth, relay: RelayState) -> BackendStatus {
    let live_probe = helper.live_probe || relay.live_probe;
    let session = if helper.available {
        SessionStatus {
            state: "ready",
            simulated: false,
            detail: SESSION_READY_DETAIL,
        }
    } else if helper.code == "unsupported" {
        SessionStatus {
            state: "blocked",
            simulated: false,
            detail: SESSION_UNSUPPORTED_DETAIL,
        }
    } else {
        SessionStatus {
            state: "blocked",
            simulated: false,
            detail: SESSION_UNAVAILABLE_DETAIL,
        }
    };
    BackendStatus {
        app_name: "goldendive",
        version: env!("CARGO_PKG_VERSION"),
        build_profile: build_profile(),
        platform: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        simulated: false,
        live_probe,
        backend_wiring: WIRING_DETAIL,
        session,
        helper,
        relay,
        commands: COMMANDS.to_vec(),
    }
}

/// Run both read-only socket probes concurrently and compose the status.
pub fn status_snapshot() -> BackendStatus {
    status_snapshot_with_auth(None)
}

/// Compose status with an optional in-memory helper auth pair (socket + token)
/// when the desktop app started the helper.
pub fn status_snapshot_with_auth(auth: Option<(&Path, &str)>) -> BackendStatus {
    let (helper, relay) = std::thread::scope(|scope| {
        let helper = scope.spawn(|| probe::helper_health_snapshot_with_auth(None, auth));
        let relay = scope.spawn(|| probe::relay_state_snapshot(None));
        let helper = helper.join().unwrap_or_else(|_| {
            probe::helper_unavailable("probe_panic", "helper probe thread panicked", "", false)
        });
        let relay = relay.join().unwrap_or_else(|_| {
            probe::relay_unavailable("probe_panic", "relay probe thread panicked", "", false)
        });
        (helper, relay)
    });
    status_snapshot_from(helper, relay)
}

pub fn version_info() -> AppVersionInfo {
    AppVersionInfo {
        name: "goldendive",
        version: env!("CARGO_PKG_VERSION"),
        tauri_version: tauri::VERSION,
        build_profile: build_profile(),
    }
}

fn probe_panic_status() -> BackendStatus {
    status_snapshot_from(
        probe::helper_unavailable("probe_panic", "helper probe task failed", "", false),
        probe::relay_unavailable("probe_panic", "relay probe task failed", "", false),
    )
}

/// Tauri command: compile metadata + live-or-unavailable helper/relay probes.
#[tauri::command]
pub async fn backend_status(
    manager: State<'_, Arc<HelperManager>>,
) -> Result<BackendStatus, String> {
    let auth = manager.shared_auth().snapshot();
    Ok(tauri::async_runtime::spawn_blocking(move || match auth {
        Some(auth) => status_snapshot_with_auth(Some((&auth.socket_path, &auth.token))),
        None => status_snapshot_with_auth(None),
    })
    .await
    .unwrap_or_else(|_| probe_panic_status()))
}

/// Tauri command: app version/build (real compile-time metadata).
#[tauri::command]
pub fn app_version() -> AppVersionInfo {
    version_info()
}

/// Tauri command: helper health over the Unix socket (read-only).
/// `socket_path` overrides `GOLDENDIVE_HELPER_SOCKET`/`~/.local/state/goldendive/native.sock`.
/// When this app started the helper, the in-memory token is attached only if
/// the resolved probe path matches the started helper's socket.
#[tauri::command]
pub async fn helper_health(
    manager: State<'_, Arc<HelperManager>>,
    socket_path: Option<String>,
) -> Result<HelperHealth, String> {
    let target = socket_path
        .as_deref()
        .filter(|value| !value.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(probe::default_helper_socket_path);
    let token = target
        .as_ref()
        .and_then(|path| manager.token_for_socket(path));
    Ok(tauri::async_runtime::spawn_blocking(move || match target {
        Some(path) => probe::helper_health_snapshot_with_auth(
            socket_path.as_deref(),
            token.as_deref().map(|token| (path.as_path(), token)),
        ),
        None => probe::helper_health_snapshot_with_auth(socket_path.as_deref(), None),
    })
    .await
    .unwrap_or_else(|_| {
        probe::helper_unavailable("probe_panic", "helper probe task failed", "", false)
    }))
}

/// Tauri command: relay worker state over the control socket (read-only).
/// `socket_path` overrides `GOLDENDIVE_INPUT_RELAY_SOCK`/`$TMPDIR/goldendive-input-relay-<uid>.sock`.
#[tauri::command]
pub async fn relay_state(socket_path: Option<String>) -> RelayState {
    tauri::async_runtime::spawn_blocking(move || {
        probe::relay_state_snapshot(socket_path.as_deref())
    })
    .await
    .unwrap_or_else(|_| {
        probe::relay_unavailable("probe_panic", "relay probe task failed", "", false)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live_helper() -> HelperHealth {
        HelperHealth {
            state: "ok".into(),
            available: true,
            code: "ok".into(),
            simulated: false,
            live_probe: true,
            detail: "helper health ok".into(),
            socket_path: "/tmp/native.sock".into(),
            pid: Some(4242),
            helper_version: Some("0.1.0".into()),
            auth_required: Some(false),
            session: Some("active".into()),
            accessibility: Some(true),
            screen_recording: Some(true),
        }
    }

    fn live_relay() -> RelayState {
        RelayState {
            state: "running".into(),
            available: true,
            code: "ok".into(),
            simulated: false,
            live_probe: true,
            detail: "relay worker run".into(),
            socket_path: "/tmp/relay.sock".into(),
            mode: Some("run".into()),
            schema_version: Some("goldendive.input-relay.status.v1".into()),
            ..RelayState::default()
        }
    }

    #[test]
    fn status_combines_live_probes_and_ready_session() {
        let status = status_snapshot_from(live_helper(), live_relay());
        assert_eq!(status.app_name, "goldendive");
        assert_eq!(status.version, env!("CARGO_PKG_VERSION"));
        assert!(!status.simulated);
        assert!(status.live_probe);
        assert_eq!(status.helper.state, "ok");
        assert!(status.helper.available);
        assert!(!status.helper.simulated);
        assert_eq!(status.relay.state, "running");
        assert!(status.relay.available);
        assert!(!status.relay.simulated);
        assert_eq!(status.session.state, "ready");
        assert!(!status.session.simulated);
        assert!(status.session.detail.contains("session_status"));
        assert_eq!(status.commands.len(), 23);
        assert!(status.commands.contains(&"open_panel"));
        assert!(status.commands.contains(&"set_panel_click_through"));
        assert!(status.commands.contains(&"session_status"));
        assert!(status.commands.contains(&"submit_task"));
        assert!(status.commands.contains(&"task_history"));
        assert!(status.commands.contains(&"helper_start"));
        assert!(status.commands.contains(&"helper_stop"));
        assert!(status.commands.contains(&"helper_status"));
        assert!(status.commands.contains(&"provider_config_get"));
        assert!(status.commands.contains(&"provider_config_save"));
        assert!(status.backend_wiring.contains("in-process session service"));
    }

    #[test]
    fn status_reports_unavailable_probes_without_fake_success() {
        let helper = probe::helper_unavailable(
            "unavailable",
            "helper socket not found",
            "/tmp/missing.sock",
            true,
        );
        let relay = probe::relay_unavailable(
            "unavailable",
            "relay socket not found",
            "/tmp/missing-relay.sock",
            true,
        );
        let status = status_snapshot_from(helper, relay);
        assert!(!status.simulated);
        assert!(status.live_probe);
        assert_eq!(status.helper.state, "unavailable");
        assert!(!status.helper.available);
        assert_eq!(status.helper.code, "unavailable");
        assert!(!status.helper.simulated);
        assert!(status.helper.live_probe);
        assert_eq!(status.relay.state, "unavailable");
        assert!(!status.relay.available);
        assert_eq!(status.relay.code, "unavailable");
        assert!(!status.relay.simulated);
        assert!(status.relay.live_probe);
        assert_eq!(status.session.state, "blocked");
        assert!(!status.session.simulated);
        assert!(status.session.detail.contains("503"));
    }

    #[test]
    fn status_live_probe_flag_requires_a_real_probe() {
        let status = status_snapshot_from(
            probe::helper_unavailable("unsupported", "non-unix", "", false),
            probe::relay_unavailable("unsupported", "non-unix", "", false),
        );
        assert!(!status.simulated);
        assert!(!status.live_probe);
        assert!(!status.helper.live_probe);
        assert!(!status.relay.live_probe);
        assert_eq!(status.helper.code, "unsupported");
    }

    #[test]
    fn version_info_is_compile_time_metadata() {
        let version = version_info();
        assert_eq!(version.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(version.tauri_version, tauri::VERSION);
        assert_eq!(version.name, "goldendive");
        assert_eq!(
            build_profile(),
            if cfg!(debug_assertions) {
                "debug"
            } else {
                "release"
            }
        );
    }

    #[test]
    fn default_status_snapshot_never_panics_without_sockets() {
        let status = status_snapshot();
        assert_eq!(status.app_name, "goldendive");
        assert!(!status.simulated);
        assert!(!status.session.simulated);
        assert_eq!(status.session.state, "blocked");
        // On Unix a probe was attempted; on other platforms we report unsupported.
        if cfg!(unix) {
            assert!(status.live_probe);
        } else {
            assert!(!status.live_probe);
            assert_eq!(status.helper.code, "unsupported");
            assert_eq!(status.relay.code, "unsupported");
        }
    }
}
