//! Native macOS window attribute layer for secondary panels.
//!
//! Tauri's builder can only express `always_on_top` (floating). On macOS we use
//! the existing `NSWindow` handle through AppKit (`objc2` / `objc2-app-kit`,
//! already transitive in the Tauri lockfile and owner-approved as a direct
//! dependency) to apply and read back:
//! - exact window level (screenSaver 1000, screenSaver-1 999, floating 3, normal 0)
//! - collection behavior (CanJoinAllSpaces | Stationary | IgnoresCycle | FullScreenAuxiliary)
//! - sharingType (explicit `.none` for Draw/Point, `.readOnly` for HUD/Output/TaskBoard,
//!   matching the upstream Skypro/OpenSkydive/StarDive default convention)
//!
//! This is an in-process readback of our own window attributes; it is not a
//! CGWindowList probe and does not claim `NSPanel`-only nonactivating style or
//! real full-screen/Space behavior (both still need manual GUI verification).

use std::time::Duration;

use gd_desktop::PanelLevel;
use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::panel_windows::PanelKind;

pub const LEVEL_NORMAL: i64 = 0;
pub const LEVEL_FLOATING: i64 = 3;
pub const LEVEL_SCREEN_SAVER_MINUS_ONE: i64 = 999;
pub const LEVEL_SCREEN_SAVER: i64 = 1000;

/// NSWindowCollectionBehavior bits (see AppKit):
/// CanJoinAllSpaces 1<<0, Stationary 1<<4, IgnoresCycle 1<<6, FullScreenAuxiliary 1<<8.
pub const COLLECTION_CAN_JOIN_ALL_SPACES: u64 = 1 << 0;
pub const COLLECTION_STATIONARY: u64 = 1 << 4;
pub const COLLECTION_IGNORES_CYCLE: u64 = 1 << 6;
pub const COLLECTION_FULL_SCREEN_AUXILIARY: u64 = 1 << 8;
pub const PANEL_COLLECTION_BEHAVIOR: u64 = COLLECTION_CAN_JOIN_ALL_SPACES
    | COLLECTION_STATIONARY
    | COLLECTION_IGNORES_CYCLE
    | COLLECTION_FULL_SCREEN_AUXILIARY;

pub const SHARING_NONE: u64 = 0;
pub const SHARING_READ_ONLY: u64 = 1;

const MAIN_THREAD_WAIT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeRequest {
    pub level: i64,
    pub collection_behavior: u64,
    pub sharing_type: u64,
}

impl NativeRequest {
    pub fn sharing_label(self) -> &'static str {
        if self.sharing_type == SHARING_NONE {
            "none"
        } else {
            "readOnly"
        }
    }
}

pub fn level_for_kind(kind: PanelKind) -> i64 {
    match kind.spec().level {
        PanelLevel::ScreenSaver => LEVEL_SCREEN_SAVER,
        PanelLevel::ScreenSaverMinusOne => LEVEL_SCREEN_SAVER_MINUS_ONE,
        PanelLevel::Floating => LEVEL_FLOATING,
        PanelLevel::Normal => LEVEL_NORMAL,
    }
}

pub fn collection_behavior_for(_kind: PanelKind) -> u64 {
    PANEL_COLLECTION_BEHAVIOR
}

pub fn sharing_type_for(kind: PanelKind) -> u64 {
    if kind.spec().sharing == gd_desktop::SharingMode::None {
        SHARING_NONE
    } else {
        SHARING_READ_ONLY
    }
}

pub fn requested_attributes(kind: PanelKind) -> NativeRequest {
    NativeRequest {
        level: level_for_kind(kind),
        collection_behavior: collection_behavior_for(kind),
        sharing_type: sharing_type_for(kind),
    }
}

/// In-process readback of our own NSWindow attributes. `live_probe` is true only
/// when the AppKit readback actually ran.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PanelNativeProbe {
    pub kind: &'static str,
    /// ok | unsupported | not_open
    pub state: &'static str,
    pub supported: bool,
    pub live_probe: bool,
    pub requested_level: i64,
    pub actual_level: Option<i64>,
    pub level_matches: Option<bool>,
    pub requested_collection_behavior: u64,
    pub actual_collection_behavior: Option<u64>,
    pub collection_behavior_matches: Option<bool>,
    pub requested_sharing_type: &'static str,
    pub requested_sharing_raw: u64,
    pub actual_sharing_raw: Option<u64>,
    pub sharing_matches: Option<bool>,
    pub window_number: Option<i64>,
    pub detail: String,
}

impl PanelNativeProbe {
    fn base(
        kind: PanelKind,
        state: &'static str,
        supported: bool,
        detail: impl Into<String>,
    ) -> Self {
        let requested = requested_attributes(kind);
        Self {
            kind: kind.id(),
            state,
            supported,
            live_probe: false,
            requested_level: requested.level,
            actual_level: None,
            level_matches: None,
            requested_collection_behavior: requested.collection_behavior,
            actual_collection_behavior: None,
            collection_behavior_matches: None,
            requested_sharing_type: requested.sharing_label(),
            requested_sharing_raw: requested.sharing_type,
            actual_sharing_raw: None,
            sharing_matches: None,
            window_number: None,
            detail: detail.into(),
        }
    }

    pub fn unsupported(kind: PanelKind) -> Self {
        Self::base(
            kind,
            "unsupported",
            false,
            "native panel attributes are only applied/read back on macOS",
        )
    }

    pub fn not_open(kind: PanelKind) -> Self {
        Self::base(
            kind,
            "not_open",
            cfg!(target_os = "macos"),
            "panel window is not open; native attributes are applied when open_panel succeeds",
        )
    }

    #[cfg(target_os = "macos")]
    fn from_readback(
        kind: PanelKind,
        requested: &NativeRequest,
        actual_level: i64,
        actual_collection_behavior: u64,
        actual_sharing_raw: u64,
        window_number: i64,
    ) -> Self {
        let level_matches = actual_level == requested.level;
        let collection_behavior_matches =
            actual_collection_behavior == requested.collection_behavior;
        let sharing_matches = actual_sharing_raw == requested.sharing_type;
        let mut mismatches = Vec::new();
        if !level_matches {
            mismatches.push("level");
        }
        if !collection_behavior_matches {
            mismatches.push("collectionBehavior");
        }
        if !sharing_matches {
            mismatches.push("sharingType");
        }
        let detail = if mismatches.is_empty() {
            "in-process NSWindow readback matches requested attributes (no CGWindowList cross-check)".to_string()
        } else {
            format!(
                "in-process NSWindow readback mismatch for {} (no CGWindowList cross-check)",
                mismatches.join(", ")
            )
        };
        Self {
            kind: kind.id(),
            state: "ok",
            supported: true,
            live_probe: true,
            requested_level: requested.level,
            actual_level: Some(actual_level),
            level_matches: Some(level_matches),
            requested_collection_behavior: requested.collection_behavior,
            actual_collection_behavior: Some(actual_collection_behavior),
            collection_behavior_matches: Some(collection_behavior_matches),
            requested_sharing_type: requested.sharing_label(),
            requested_sharing_raw: requested.sharing_type,
            actual_sharing_raw: Some(actual_sharing_raw),
            sharing_matches: Some(sharing_matches),
            window_number: Some(window_number),
            detail,
        }
    }
}

#[cfg(target_os = "macos")]
fn run_on_main_blocking<R, F>(app: &AppHandle, f: F) -> Result<R, String>
where
    R: Send + 'static,
    F: FnOnce(&AppHandle) -> R + Send + 'static,
{
    if objc2::MainThreadMarker::new().is_some() {
        return Ok(f(app));
    }
    let app_inner = app.clone();
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    app.run_on_main_thread(move || {
        let _ = tx.send(f(&app_inner));
    })
    .map_err(|error| format!("failed to schedule main-thread panel task: {error}"))?;
    rx.recv_timeout(MAIN_THREAD_WAIT)
        .map_err(|_| "main-thread panel task timed out".to_string())
}

#[cfg(target_os = "macos")]
fn window_attributes(window: &WebviewWindow) -> Result<(i64, u64, u64, i64), String> {
    let pointer = window
        .ns_window()
        .map_err(|error| format!("native NSWindow handle unavailable: {error}"))?;
    if pointer.is_null() {
        return Err("native NSWindow handle is null".into());
    }
    let ns_window: &objc2_app_kit::NSWindow = unsafe { &*pointer.cast() };
    let level = ns_window.level() as i64;
    let collection_behavior = ns_window.collectionBehavior().bits() as u64;
    let sharing_raw = ns_window.sharingType().0 as u64;
    let window_number = ns_window.windowNumber() as i64;
    Ok((level, collection_behavior, sharing_raw, window_number))
}

#[cfg(target_os = "macos")]
fn apply_on_main(
    app: &AppHandle,
    kind: PanelKind,
    label: &str,
) -> Result<PanelNativeProbe, String> {
    let Some(window) = app.get_webview_window(label) else {
        return Ok(PanelNativeProbe::not_open(kind));
    };
    let pointer = window
        .ns_window()
        .map_err(|error| format!("native NSWindow handle unavailable: {error}"))?;
    if pointer.is_null() {
        return Err("native NSWindow handle is null".into());
    }
    let ns_window: &objc2_app_kit::NSWindow = unsafe { &*pointer.cast() };
    let requested = requested_attributes(kind);
    ns_window.setLevel(requested.level as objc2::ffi::NSInteger);
    ns_window.setCollectionBehavior(objc2_app_kit::NSWindowCollectionBehavior(
        requested.collection_behavior as usize,
    ));
    ns_window.setSharingType(objc2_app_kit::NSWindowSharingType(
        requested.sharing_type as usize,
    ));
    let (level, collection_behavior, sharing_raw, window_number) = window_attributes(&window)?;
    Ok(PanelNativeProbe::from_readback(
        kind,
        &requested,
        level,
        collection_behavior,
        sharing_raw,
        window_number,
    ))
}

#[cfg(target_os = "macos")]
fn probe_on_main(app: &AppHandle, kind: PanelKind) -> Result<PanelNativeProbe, String> {
    let Some(window) = app.get_webview_window(kind.window_label()) else {
        return Ok(PanelNativeProbe::not_open(kind));
    };
    let requested = requested_attributes(kind);
    let (level, collection_behavior, sharing_raw, window_number) = window_attributes(&window)?;
    Ok(PanelNativeProbe::from_readback(
        kind,
        &requested,
        level,
        collection_behavior,
        sharing_raw,
        window_number,
    ))
}

/// Apply exact level, collection behavior and sharing type to an open panel
/// window. Safe to call from a sync Tauri command (main thread) or from a
/// background thread (task is marshalled to the main thread and awaited).
pub fn apply_panel_native(app: &AppHandle, kind: PanelKind) -> Result<PanelNativeProbe, String> {
    apply_panel_native_label(app, kind, kind.window_label().to_string())
}

/// Apply native attributes to one specific window label (base panel or a
/// per-display Draw/Point overlay window). The probe still reports `kind`.
pub fn apply_panel_native_label(
    app: &AppHandle,
    kind: PanelKind,
    label: String,
) -> Result<PanelNativeProbe, String> {
    #[cfg(target_os = "macos")]
    {
        run_on_main_blocking(app, move |app| apply_on_main(app, kind, &label))?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, label);
        Ok(PanelNativeProbe::unsupported(kind))
    }
}

/// Read back the current native attributes of an open panel window.
pub fn probe_panel_native(app: &AppHandle, kind: PanelKind) -> Result<PanelNativeProbe, String> {
    #[cfg(target_os = "macos")]
    {
        run_on_main_blocking(app, move |app| probe_on_main(app, kind))?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        Ok(PanelNativeProbe::unsupported(kind))
    }
}

/// Tauri command: in-process NSWindow attribute readback for an open panel.
/// Returns `state: "not_open"` when the panel has no window and `unsupported`
/// on non-macOS; never claims live values without an actual readback.
#[tauri::command]
pub async fn panel_native_probe(app: AppHandle, kind: String) -> Result<PanelNativeProbe, String> {
    let kind = PanelKind::parse(&kind)?;
    tauri::async_runtime::spawn_blocking(move || probe_panel_native(&app, kind))
        .await
        .map_err(|error| format!("panel native probe task failed: {error}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requested_attributes_match_spec_and_user_decisions() {
        let draw = requested_attributes(PanelKind::Draw);
        assert_eq!(draw.level, LEVEL_SCREEN_SAVER_MINUS_ONE);
        assert_eq!(draw.level, 999);
        assert_eq!(draw.sharing_type, SHARING_NONE);
        assert_eq!(draw.sharing_label(), "none");
        assert_eq!(draw.collection_behavior, PANEL_COLLECTION_BEHAVIOR);

        let point = requested_attributes(PanelKind::Point);
        assert_eq!(point.level, LEVEL_SCREEN_SAVER);
        assert_eq!(point.level, 1000);
        assert_eq!(point.sharing_type, SHARING_NONE);

        let hud = requested_attributes(PanelKind::Hud);
        assert_eq!(hud.level, LEVEL_FLOATING);
        assert_eq!(hud.level, 3);
        assert_eq!(hud.sharing_type, SHARING_READ_ONLY);
        assert_eq!(hud.sharing_label(), "readOnly");

        let output = requested_attributes(PanelKind::Output);
        assert_eq!(output.level, 3);
        assert_eq!(output.sharing_type, SHARING_READ_ONLY);

        let board = requested_attributes(PanelKind::TaskBoard);
        assert_eq!(board.level, LEVEL_NORMAL);
        assert_eq!(board.sharing_type, SHARING_READ_ONLY);
    }

    #[test]
    fn collection_behavior_bits_cover_spaces_fullscreen_stationary_cycle() {
        let bits = PANEL_COLLECTION_BEHAVIOR;
        assert_eq!(
            bits & COLLECTION_CAN_JOIN_ALL_SPACES,
            COLLECTION_CAN_JOIN_ALL_SPACES
        );
        assert_eq!(
            bits & COLLECTION_FULL_SCREEN_AUXILIARY,
            COLLECTION_FULL_SCREEN_AUXILIARY
        );
        assert_eq!(bits & COLLECTION_STATIONARY, COLLECTION_STATIONARY);
        assert_eq!(bits & COLLECTION_IGNORES_CYCLE, COLLECTION_IGNORES_CYCLE);
        assert_eq!(bits, 337);
        for kind in PanelKind::ALL {
            assert_eq!(collection_behavior_for(kind), bits);
        }
    }

    #[test]
    fn unsupported_and_not_open_probes_never_claim_live_values() {
        for kind in PanelKind::ALL {
            let unsupported = PanelNativeProbe::unsupported(kind);
            assert_eq!(unsupported.state, "unsupported");
            assert!(!unsupported.supported);
            assert!(!unsupported.live_probe);
            assert!(unsupported.actual_level.is_none());
            assert!(unsupported.actual_collection_behavior.is_none());
            assert!(unsupported.actual_sharing_raw.is_none());
            assert!(unsupported.window_number.is_none());

            let not_open = PanelNativeProbe::not_open(kind);
            assert_eq!(not_open.state, "not_open");
            assert!(!not_open.live_probe);
            assert_eq!(not_open.supported, cfg!(target_os = "macos"));
            assert_eq!(not_open.requested_level, level_for_kind(kind));
            assert!(not_open.actual_level.is_none());
        }
    }

    #[test]
    fn probe_serializes_camel_case_contract() {
        let value = serde_json::to_value(PanelNativeProbe::not_open(PanelKind::Draw)).unwrap();
        assert_eq!(value["kind"], "draw");
        assert_eq!(value["state"], "not_open");
        assert_eq!(value["liveProbe"], false);
        assert_eq!(value["requestedLevel"], 999);
        assert_eq!(value["requestedCollectionBehavior"], 337);
        assert_eq!(value["requestedSharingType"], "none");
        assert_eq!(value["requestedSharingRaw"], 0);
    }
}
