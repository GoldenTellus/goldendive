//! Window/panel specifications exposed to the UI from the pure `gd-desktop` crate.
//! These are specifications only (`live_probe: false`); runtime macOS probes are pending.

use gd_desktop::{spec_for, KeyPolicy, PanelLevel, SharingMode, WindowKind};
use serde::Serialize;

pub const SPEC_SOURCE: &str = "gd-desktop::spec_for";

const NOTE_NONE: &str =
    "Explicit sharingType=.none in the panel specification; native readback via panel_native_probe when open (static spec itself is not live-probed).";
const NOTE_POC_PENDING: &str =
    "Sharing type decided ReadOnly (matches upstream default convention); native readback via panel_native_probe when open.";
const NOTE_NORMAL: &str =
    "Normal key/main window; shared readOnly; native readback via panel_native_probe when open.";

const ALL_KINDS: [WindowKind; 10] = [
    WindowKind::Overlay,
    WindowKind::Draw,
    WindowKind::Confirm,
    WindowKind::Island,
    WindowKind::Hud,
    WindowKind::Output,
    WindowKind::Point,
    WindowKind::PermissionHelper,
    WindowKind::Dashboard,
    WindowKind::Settings,
];

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PanelSpecDto {
    pub kind: &'static str,
    pub level: &'static str,
    pub nonactivating: bool,
    pub click_through: bool,
    pub key_policy: &'static str,
    pub sharing: &'static str,
    pub source: &'static str,
    pub live_probe: bool,
    pub note: &'static str,
}

pub(crate) fn kind_name(kind: WindowKind) -> &'static str {
    match kind {
        WindowKind::Overlay => "overlay",
        WindowKind::Draw => "draw",
        WindowKind::Confirm => "confirm",
        WindowKind::Island => "island",
        WindowKind::Hud => "hud",
        WindowKind::Output => "output",
        WindowKind::Point => "point",
        WindowKind::PermissionHelper => "permissionHelper",
        WindowKind::Dashboard => "dashboard",
        WindowKind::Settings => "settings",
    }
}

pub(crate) fn level_name(level: PanelLevel) -> &'static str {
    match level {
        PanelLevel::ScreenSaver => "screenSaver",
        PanelLevel::ScreenSaverMinusOne => "screenSaverMinusOne",
        PanelLevel::Floating => "floating",
        PanelLevel::Normal => "normal",
    }
}

pub(crate) fn sharing_name(sharing: SharingMode) -> &'static str {
    match sharing {
        SharingMode::None => "none",
        SharingMode::ReadOnly => "readOnly",
    }
}

pub(crate) fn key_policy_name(policy: KeyPolicy) -> &'static str {
    match policy {
        KeyPolicy::Never => "never",
        KeyPolicy::WhenClicked => "whenClicked",
        KeyPolicy::TypingOrApproval => "typingOrApproval",
        KeyPolicy::Always => "always",
    }
}

fn note_for(kind: WindowKind) -> &'static str {
    match kind {
        WindowKind::Hud | WindowKind::Output => NOTE_POC_PENDING,
        WindowKind::Dashboard | WindowKind::Settings => NOTE_NORMAL,
        _ => NOTE_NONE,
    }
}

pub fn panel_spec_snapshot() -> Vec<PanelSpecDto> {
    ALL_KINDS
        .iter()
        .map(|&kind| {
            let spec = spec_for(kind);
            PanelSpecDto {
                kind: kind_name(kind),
                level: level_name(spec.level),
                nonactivating: spec.nonactivating,
                click_through: spec.click_through,
                key_policy: key_policy_name(spec.key_policy),
                sharing: sharing_name(spec.sharing),
                source: SPEC_SOURCE,
                live_probe: false,
                note: note_for(kind),
            }
        })
        .collect()
}

/// Tauri command: panel specs from gd-desktop (specification; no runtime probe).
#[tauri::command]
pub fn panel_specs() -> Vec<PanelSpecDto> {
    panel_spec_snapshot()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_all_ten_window_kinds_from_gd_desktop() {
        let specs = panel_spec_snapshot();
        assert_eq!(specs.len(), 10);
        assert_eq!(
            specs.iter().map(|s| s.kind).collect::<Vec<_>>(),
            vec![
                "overlay",
                "draw",
                "confirm",
                "island",
                "hud",
                "output",
                "point",
                "permissionHelper",
                "dashboard",
                "settings"
            ]
        );
        assert!(specs.iter().all(|s| s.source == SPEC_SOURCE));
        assert!(specs.iter().all(|s| !s.live_probe));
    }

    #[test]
    fn overlay_draw_point_have_explicit_none_sharing_and_expected_levels() {
        let specs = panel_spec_snapshot();
        let by_kind = |kind: &str| specs.iter().find(|s| s.kind == kind).unwrap();
        assert_eq!(by_kind("overlay").sharing, "none");
        assert_eq!(by_kind("overlay").level, "screenSaver");
        assert!(by_kind("overlay").nonactivating);
        assert!(by_kind("overlay").click_through);
        assert_eq!(by_kind("draw").level, "screenSaverMinusOne");
        assert_eq!(by_kind("draw").key_policy, "never");
        assert_eq!(by_kind("draw").sharing, "none");
        assert_eq!(by_kind("point").level, "screenSaver");
        assert_eq!(by_kind("point").key_policy, "never");
        assert_eq!(by_kind("permissionHelper").sharing, "none");
        assert_eq!(by_kind("island").key_policy, "typingOrApproval");
        assert_eq!(by_kind("confirm").sharing, "none");
    }

    #[test]
    fn hud_output_are_conservative_and_dashboard_settings_are_normal_key() {
        let specs = panel_spec_snapshot();
        let by_kind = |kind: &str| specs.iter().find(|s| s.kind == kind).unwrap();
        assert_eq!(by_kind("hud").sharing, "readOnly");
        assert_eq!(by_kind("hud").level, "floating");
        assert_eq!(by_kind("hud").key_policy, "whenClicked");
        assert_eq!(by_kind("output").sharing, "readOnly");
        assert!(by_kind("output").click_through);
        for kind in ["dashboard", "settings"] {
            let row = by_kind(kind);
            assert_eq!(row.level, "normal");
            assert!(!row.nonactivating);
            assert_eq!(row.key_policy, "always");
            assert_eq!(row.sharing, "readOnly");
        }
    }
}
