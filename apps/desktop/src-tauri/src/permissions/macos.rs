//! macOS read-only TCC preflight probes.
//! Only preflight/query APIs are called; no `CGRequest*`, `AXIsProcessTrustedWithOptions`,
//! `AVCaptureDevice.requestAccess*`, driver install or `tccutil` call is made.

use std::ffi::c_void;
use std::path::Path;

use super::{
    classify_driver_extension, driver_detail, DriverExtensionStatus, PermissionItem,
    PermissionStateValue, PermissionStatus, KARABINER_DAEMON_PATH, KARABINER_MANAGER_PATH,
    MACOS_NOTE, OWNER_ACCESSIBILITY, OWNER_DRIVER_EXTENSION, OWNER_INPUT_MONITORING,
    OWNER_MICROPHONE, OWNER_SCREEN_RECORDING,
};

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGPreflightListenEventAccess() -> bool;
}

#[link(name = "AVFoundation", kind = "framework")]
extern "C" {
    #[allow(non_upper_case_globals)]
    static AVMediaTypeAudio: *const c_void;
}

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const i8) -> *mut c_void;
    fn sel_registerName(name: *const i8) -> *mut c_void;
    // Declared without a prototype and cast to the exact arm64 msgSend shape below.
    // Calling the C variadic form directly from Rust miscompiles the third argument on arm64.
    fn objc_msgSend();
}

type ObjcMsgSend3 = unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_void) -> isize;

fn granted_state(value: bool) -> PermissionStateValue {
    if value {
        PermissionStateValue::Granted
    } else {
        PermissionStateValue::NotGranted
    }
}

fn audio_authorization_state() -> (PermissionStateValue, &'static str) {
    // AVAuthorizationStatus: 0 notDetermined, 1 restricted, 2 denied, 3 authorized.
    unsafe {
        let class = objc_getClass(c"AVCaptureDevice".as_ptr());
        let selector = sel_registerName(c"authorizationStatusForMediaType:".as_ptr());
        if class.is_null() || selector.is_null() {
            return (
                PermissionStateValue::Unknown,
                "AVCaptureDevice ObjC class/symbol not available",
            );
        }
        let media_type = AVMediaTypeAudio;
        if media_type.is_null() {
            return (
                PermissionStateValue::Unknown,
                "AVMediaTypeAudio symbol is null",
            );
        }
        let msg_send: ObjcMsgSend3 = std::mem::transmute(objc_msgSend as *const ());
        let status = msg_send(class, selector, media_type);
        match status {
            0 => (
                PermissionStateValue::NotDetermined,
                "AVCaptureDevice authorization status: notDetermined",
            ),
            1 => (
                PermissionStateValue::Restricted,
                "AVCaptureDevice authorization status: restricted",
            ),
            2 => (
                PermissionStateValue::Denied,
                "AVCaptureDevice authorization status: denied",
            ),
            3 => (
                PermissionStateValue::Granted,
                "AVCaptureDevice authorization status: authorized",
            ),
            _ => (
                PermissionStateValue::Unknown,
                "AVCaptureDevice authorization status: unknown value",
            ),
        }
    }
}

pub fn probe(checked_at_ms: Option<u64>) -> PermissionStatus {
    let ax = unsafe { AXIsProcessTrusted() };
    let screen = unsafe { CGPreflightScreenCaptureAccess() };
    let listen = unsafe { CGPreflightListenEventAccess() };
    let (audio_state, audio_detail) = audio_authorization_state();

    let items = vec![
        PermissionItem {
            id: "accessibility",
            label: "Accessibility",
            state: granted_state(ax),
            probed: true,
            method: "AXIsProcessTrusted()",
            detail: format!("AXIsProcessTrusted() returned {ax} (read-only; no prompt)."),
            owner_step: OWNER_ACCESSIBILITY,
        },
        PermissionItem {
            id: "screenRecording",
            label: "Screen Recording",
            state: granted_state(screen),
            probed: true,
            method: "CGPreflightScreenCaptureAccess()",
            detail: format!(
                "CGPreflightScreenCaptureAccess() returned {screen}; quit and reopen after granting (read-only; no prompt)."
            ),
            owner_step: OWNER_SCREEN_RECORDING,
        },
        PermissionItem {
            id: "microphone",
            label: "Microphone",
            state: audio_state,
            probed: true,
            method: "AVCaptureDevice.authorizationStatus(.audio)",
            detail: format!("{audio_detail} (read-only; no prompt)."),
            owner_step: OWNER_MICROPHONE,
        },
        PermissionItem {
            id: "inputMonitoring",
            label: "Input Monitoring",
            state: granted_state(listen),
            probed: true,
            method: "CGPreflightListenEventAccess()",
            detail: format!("CGPreflightListenEventAccess() returned {listen} (read-only; no prompt)."),
            owner_step: OWNER_INPUT_MONITORING,
        },
    ];

    let daemon_present = Path::new(KARABINER_DAEMON_PATH).exists();
    let manager_present = Path::new(KARABINER_MANAGER_PATH).exists();
    let (state, detected_paths) = classify_driver_extension(daemon_present, manager_present);

    PermissionStatus {
        platform: "macos",
        probed: true,
        checked_at_ms,
        simulated: false,
        items,
        driver_extension: DriverExtensionStatus {
            state,
            detected_paths,
            probed: true,
            detail: driver_detail(state).to_string(),
            approval_note: OWNER_DRIVER_EXTENSION, // Owner step; also used as the approval note.
        },
        note: MACOS_NOTE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::permissions::DriverExtensionState;

    #[test]
    fn macos_probe_is_read_only_and_returns_four_ordered_items() {
        let status = probe(Some(42));
        assert_eq!(status.platform, "macos");
        assert!(status.probed);
        assert!(!status.simulated);
        assert_eq!(status.checked_at_ms, Some(42));
        assert_eq!(status.note, MACOS_NOTE);
        assert_eq!(
            status.items.iter().map(|item| item.id).collect::<Vec<_>>(),
            vec![
                "accessibility",
                "screenRecording",
                "microphone",
                "inputMonitoring"
            ]
        );
        for item in &status.items {
            assert!(item.probed);
            assert!(!item.method.is_empty());
            assert!(!item.detail.is_empty());
            assert!(!item.owner_step.is_empty());
            assert!(matches!(
                item.state,
                PermissionStateValue::Granted
                    | PermissionStateValue::NotGranted
                    | PermissionStateValue::Denied
                    | PermissionStateValue::NotDetermined
                    | PermissionStateValue::Restricted
                    | PermissionStateValue::Unknown
            ));
        }
        assert!(status.driver_extension.probed);
        assert!(matches!(
            status.driver_extension.state,
            DriverExtensionState::Installed
                | DriverExtensionState::Partial
                | DriverExtensionState::NotDetected
                | DriverExtensionState::Unknown
        ));
        assert_eq!(
            status.driver_extension.approval_note,
            OWNER_DRIVER_EXTENSION
        );
    }
}
