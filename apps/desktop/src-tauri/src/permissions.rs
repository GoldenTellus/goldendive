//! Permission and driver-extension status for the desktop shell.
//! macOS probes are read-only preflight calls; nothing prompts, requests or mutates TCC/drivers.
//! Non-macOS targets compile and return explicit `unsupported` results.

#[cfg(target_os = "macos")]
mod macos;

use serde::Serialize;

pub const OWNER_ACCESSIBILITY: &str =
    "System Settings → Privacy & Security → Accessibility → enable goldendive. Preflight: AXIsProcessTrusted() (read-only).";
pub const OWNER_SCREEN_RECORDING: &str =
    "System Settings → Privacy & Security → Screen & System Audio Recording → enable goldendive; quit and reopen after granting. Preflight: CGPreflightScreenCaptureAccess() (read-only).";
pub const OWNER_MICROPHONE: &str =
    "System Settings → Privacy & Security → Microphone → enable goldendive. Preflight: AVCaptureDevice.authorizationStatus(audio) (read-only; no prompt).";
pub const OWNER_INPUT_MONITORING: &str =
    "System Settings → Privacy & Security → Input Monitoring → enable goldendive. Preflight: CGPreflightListenEventAccess() (read-only).";
pub const OWNER_DRIVER_EXTENSION: &str =
    "Optional: install Karabiner-DriverKit-VirtualHIDDevice v9 + bridge with scripts/install_vhid.sh, then approve the extension in System Settings → General → Login Items & Extensions → Driver Extensions. The shell never installs/removes drivers or runs tccutil.";

pub const KARABINER_DAEMON_PATH: &str = "/Library/Application Support/org.pqrs/Karabiner-DriverKit-VirtualHIDDevice/Applications/Karabiner-VirtualHIDDevice-Daemon.app/Contents/MacOS/Karabiner-VirtualHIDDevice-Daemon";
pub const KARABINER_MANAGER_PATH: &str =
    "/Applications/.Karabiner-VirtualHIDDevice-Manager.app/Contents/MacOS/Karabiner-VirtualHIDDevice-Manager";

pub const MACOS_NOTE: &str = "Read-only macOS preflight: AXIsProcessTrusted, CGPreflightScreenCaptureAccess, AVCaptureDevice.authorizationStatus(.audio), CGPreflightListenEventAccess. No system prompts, permission requests, driver installs or tccutil changes are made.";

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PermissionStateValue {
    Granted,
    NotGranted,
    Denied,
    NotDetermined,
    Restricted,
    Unknown,
    Unsupported,
    Error,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DriverExtensionState {
    Installed,
    Partial,
    NotDetected,
    Unknown,
    Unsupported,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PermissionItem {
    pub id: &'static str,
    pub label: &'static str,
    pub state: PermissionStateValue,
    pub probed: bool,
    pub method: &'static str,
    pub detail: String,
    pub owner_step: &'static str,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DriverExtensionStatus {
    pub state: DriverExtensionState,
    pub detected_paths: Vec<String>,
    pub probed: bool,
    pub detail: String,
    pub approval_note: &'static str,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PermissionStatus {
    pub platform: &'static str,
    pub probed: bool,
    pub checked_at_ms: Option<u64>,
    pub simulated: bool,
    pub items: Vec<PermissionItem>,
    pub driver_extension: DriverExtensionStatus,
    pub note: &'static str,
}

pub fn now_ms() -> Option<u64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis() as u64)
}

/// Pure classification of the Karabiner DriverKit files. Does not verify extension approval.
pub fn classify_driver_extension(
    daemon_present: bool,
    manager_present: bool,
) -> (DriverExtensionState, Vec<String>) {
    match (daemon_present, manager_present) {
        (true, true) => (
            DriverExtensionState::Installed,
            vec![
                KARABINER_DAEMON_PATH.to_string(),
                KARABINER_MANAGER_PATH.to_string(),
            ],
        ),
        (true, false) => (
            DriverExtensionState::Partial,
            vec![KARABINER_DAEMON_PATH.to_string()],
        ),
        (false, true) => (
            DriverExtensionState::Partial,
            vec![KARABINER_MANAGER_PATH.to_string()],
        ),
        (false, false) => (DriverExtensionState::NotDetected, Vec::new()),
    }
}

pub fn driver_detail(state: DriverExtensionState) -> &'static str {
    match state {
        DriverExtensionState::Installed => {
            "Karabiner DriverKit files detected at standard paths. Extension approval is not verified here; check System Settings → General → Login Items & Extensions → Driver Extensions."
        }
        DriverExtensionState::Partial => {
            "Only part of the Karabiner DriverKit files was detected; check the installation and extension approval."
        }
        DriverExtensionState::NotDetected => {
            "Karabiner DriverKit files not detected at the standard paths; the optional installer script has not been run."
        }
        DriverExtensionState::Unknown => "Driver extension state is unknown.",
        DriverExtensionState::Unsupported => "Driver extension detection is macOS-only in this shell.",
    }
}

#[cfg(not(target_os = "macos"))]
fn unsupported_status() -> PermissionStatus {
    let os = std::env::consts::OS;
    let items = vec![
        PermissionItem {
            id: "accessibility",
            label: "Accessibility",
            state: PermissionStateValue::Unsupported,
            probed: false,
            method: "AXIsProcessTrusted() — macOS only",
            detail: format!("Permission preflight is not implemented for {os} in this shell."),
            owner_step: OWNER_ACCESSIBILITY,
        },
        PermissionItem {
            id: "screenRecording",
            label: "Screen Recording",
            state: PermissionStateValue::Unsupported,
            probed: false,
            method: "CGPreflightScreenCaptureAccess() — macOS only",
            detail: format!("Permission preflight is not implemented for {os} in this shell."),
            owner_step: OWNER_SCREEN_RECORDING,
        },
        PermissionItem {
            id: "microphone",
            label: "Microphone",
            state: PermissionStateValue::Unsupported,
            probed: false,
            method: "AVCaptureDevice.authorizationStatus(.audio) — macOS only",
            detail: format!("Permission preflight is not implemented for {os} in this shell."),
            owner_step: OWNER_MICROPHONE,
        },
        PermissionItem {
            id: "inputMonitoring",
            label: "Input Monitoring",
            state: PermissionStateValue::Unsupported,
            probed: false,
            method: "CGPreflightListenEventAccess() — macOS only",
            detail: format!("Permission preflight is not implemented for {os} in this shell."),
            owner_step: OWNER_INPUT_MONITORING,
        },
    ];
    PermissionStatus {
        platform: os,
        probed: false,
        checked_at_ms: None,
        simulated: false,
        items,
        driver_extension: DriverExtensionStatus {
            state: DriverExtensionState::Unsupported,
            detected_paths: Vec::new(),
            probed: false,
            detail: driver_detail(DriverExtensionState::Unsupported).to_string(),
            approval_note: OWNER_DRIVER_EXTENSION,
        },
        note:
            "Permission preflight is macOS-only in this shell; no state is probed on this platform.",
    }
}

pub fn permission_snapshot() -> PermissionStatus {
    #[cfg(target_os = "macos")]
    {
        macos::probe(now_ms())
    }
    #[cfg(not(target_os = "macos"))]
    {
        unsupported_status()
    }
}

/// Tauri command: read-only permission preflight (real on macOS; unsupported elsewhere).
#[tauri::command]
pub fn permission_status() -> PermissionStatus {
    permission_snapshot()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_steps_are_present_and_explicit() {
        for step in [
            OWNER_ACCESSIBILITY,
            OWNER_SCREEN_RECORDING,
            OWNER_MICROPHONE,
            OWNER_INPUT_MONITORING,
            OWNER_DRIVER_EXTENSION,
        ] {
            assert!(step.len() > 20);
            assert!(step.contains("System Settings"));
        }
        assert!(OWNER_DRIVER_EXTENSION.contains("scripts/install_vhid.sh"));
        assert!(OWNER_DRIVER_EXTENSION.contains("never installs/removes drivers"));
    }

    #[test]
    fn driver_classification_covers_installed_partial_and_missing() {
        let (installed, paths) = classify_driver_extension(true, true);
        assert_eq!(installed, DriverExtensionState::Installed);
        assert_eq!(paths.len(), 2);
        assert!(paths.iter().any(|path| path == KARABINER_DAEMON_PATH));
        assert!(paths.iter().any(|path| path == KARABINER_MANAGER_PATH));

        let (partial_daemon, paths) = classify_driver_extension(true, false);
        assert_eq!(partial_daemon, DriverExtensionState::Partial);
        assert_eq!(paths, vec![KARABINER_DAEMON_PATH.to_string()]);

        let (partial_manager, paths) = classify_driver_extension(false, true);
        assert_eq!(partial_manager, DriverExtensionState::Partial);
        assert_eq!(paths, vec![KARABINER_MANAGER_PATH.to_string()]);

        let (missing, paths) = classify_driver_extension(false, false);
        assert_eq!(missing, DriverExtensionState::NotDetected);
        assert!(paths.is_empty());
        for state in [
            DriverExtensionState::Installed,
            DriverExtensionState::Partial,
            DriverExtensionState::NotDetected,
            DriverExtensionState::Unknown,
            DriverExtensionState::Unsupported,
        ] {
            assert!(!driver_detail(state).is_empty());
        }
    }

    #[test]
    fn now_ms_is_available() {
        assert!(now_ms().is_some_and(|ms| ms > 0));
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn non_macos_reports_unsupported_not_granted() {
        let status = permission_snapshot();
        assert!(!status.probed);
        assert!(status
            .items
            .iter()
            .all(|item| item.state == PermissionStateValue::Unsupported));
        assert_eq!(
            status.driver_extension.state,
            DriverExtensionState::Unsupported
        );
    }
}
