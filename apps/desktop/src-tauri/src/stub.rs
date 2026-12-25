//! In-memory backend stubs for the desktop shell.
//! Every payload says `simulated: true` and reports not-connected/unconfigured states;
//! nothing here claims a live helper, relay or session.

use serde::Serialize;

pub const STUB_DETAIL: &str =
    "Stub in-memory backend: gd-mcp/helper wiring is not implemented in this shell. No live state is reported.";
pub const SESSION_DETAIL: &str =
    "No live session. The UI blocks session/frame capture until explicit onboarding consent; backend session wiring is pending.";
pub const HELPER_DETAIL: &str =
    "Stub in-memory backend: helper supervisor is not wired; health is not connected.";
pub const RELAY_DETAIL: &str =
    "Stub in-memory backend: relay/provider system is not wired; relay state is unconfigured.";

pub const COMMANDS: [&str; 6] = [
    "backend_status",
    "app_version",
    "helper_health",
    "relay_state",
    "permission_status",
    "panel_specs",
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
pub struct HelperHealth {
    pub state: &'static str,
    pub simulated: bool,
    pub detail: &'static str,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RelayState {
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
    pub simulated: bool,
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

pub fn helper_health_snapshot() -> HelperHealth {
    HelperHealth {
        state: "notConnected",
        simulated: true,
        detail: HELPER_DETAIL,
    }
}

pub fn relay_snapshot() -> RelayState {
    RelayState {
        state: "unconfigured",
        simulated: true,
        detail: RELAY_DETAIL,
    }
}

pub fn status_snapshot() -> BackendStatus {
    BackendStatus {
        app_name: "goldendive",
        version: env!("CARGO_PKG_VERSION"),
        build_profile: build_profile(),
        platform: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        simulated: true,
        backend_wiring: STUB_DETAIL,
        session: SessionStatus {
            state: "inactive",
            simulated: true,
            detail: SESSION_DETAIL,
        },
        helper: helper_health_snapshot(),
        relay: relay_snapshot(),
        commands: COMMANDS.to_vec(),
    }
}

pub fn version_info() -> AppVersionInfo {
    AppVersionInfo {
        name: "goldendive",
        version: env!("CARGO_PKG_VERSION"),
        tauri_version: tauri::VERSION,
        build_profile: build_profile(),
    }
}

/// Tauri command: status summary (stub/in-memory).
#[tauri::command]
pub fn backend_status() -> BackendStatus {
    status_snapshot()
}

/// Tauri command: app version/build (real compile-time metadata).
#[tauri::command]
pub fn app_version() -> AppVersionInfo {
    version_info()
}

/// Tauri command: helper health (stub).
#[tauri::command]
pub fn helper_health() -> HelperHealth {
    helper_health_snapshot()
}

/// Tauri command: relay state (stub).
#[tauri::command]
pub fn relay_state() -> RelayState {
    relay_snapshot()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_status_never_claims_live_success() {
        let status = status_snapshot();
        assert!(status.simulated);
        assert_eq!(status.app_name, "goldendive");
        assert_eq!(status.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(status.session.state, "inactive");
        assert!(status.session.simulated);
        assert_eq!(status.helper.state, "notConnected");
        assert!(status.helper.simulated);
        assert_eq!(status.relay.state, "unconfigured");
        assert!(status.relay.simulated);
        assert_eq!(status.commands.len(), 6);
        assert!(status.backend_wiring.contains("not implemented"));
    }

    #[test]
    fn version_and_helper_relay_are_honest() {
        let version = version_info();
        assert_eq!(version.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(version.tauri_version, tauri::VERSION);
        assert_eq!(version.name, "goldendive");
        assert_ne!(helper_health_snapshot().state, "ok");
        assert_ne!(relay_snapshot().state, "configured");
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
    fn command_wrappers_match_snapshots() {
        assert_eq!(backend_status(), status_snapshot());
        assert_eq!(app_version(), version_info());
        assert_eq!(helper_health(), helper_health_snapshot());
        assert_eq!(relay_state(), relay_snapshot());
    }
}
