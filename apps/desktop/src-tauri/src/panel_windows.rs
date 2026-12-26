//! Real secondary panel windows for the desktop shell (HUD, Draw/Overlay, Point,
//! Task board, Output card).
//!
//! Each window is created with [`tauri::WebviewWindowBuilder`] using safe defaults
//! derived from [`gd_desktop::spec_for`]: borderless, transparent, always-on-top
//! for floating/screenSaver specs (Tauri maps on-top to `NSFloatingWindowLevel`),
//! skip-taskbar, visible on all workspaces, focus best-effort and click-through via
//! `set_ignore_cursor_events`. The window sharing type is applied through Tauri's
//! `content_protected` (`true` -> `NSWindowSharingType::None`, `false` -> `ReadOnly`).
//!
//! On macOS, HUD/Output/TaskBoard request `NSVisualEffectView` vibrancy through
//! Tauri `WindowEffectsConfig` (Liquid Glass Regular on macOS 26+ with a per-kind
//! material fallback on macOS 14–15). Draw/Point stay fully transparent with no
//! effect so they never obscure the underlying content. Draw/Point full-screen
//! geometry targets one selected monitor (`open_panel(monitor = <index>)`) using
//! Tauri's `available_monitors()`/`primary_monitor()` in logical coordinates.
//!
//! On macOS a native AppKit layer (`panel_native`) applies the exact window
//! level, collection behavior and sharingType through the window's NSWindow
//! handle and reads them back in-process (`panel_native_probe`). Tauri 2 still
//! does not expose NSPanel nonactivating style masks or `CGEventTap`; those
//! remain documented limitations. The panel state reported here is shell-tracked
//! window state, not a CGWindowList runtime probe.
//!
//! Inputs are restricted to the five allowlisted panel ids; window labels, titles,
//! routes and sizes are static per kind. Monitor indices are validated against the
//! enumerated monitor list. No arbitrary label/path/geometry is accepted from the
//! frontend.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Mutex;

use gd_desktop::{spec_for, KeyPolicy, PanelLevel, PanelSpec, SharingMode, WindowKind};
use serde::Serialize;
use tauri::utils::config::WindowEffectsConfig;
use tauri::utils::{WindowEffect, WindowEffectState};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Monitor, State, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder,
};

use crate::panel_specs::{key_policy_name, kind_name, level_name, sharing_name};

pub const PANEL_STATE_EVENT: &str = "panel://state";

pub const SNAPSHOT_DETAIL: &str =
    "Real Tauri secondary WebView windows created via WebviewWindowBuilder with safe defaults from gd-desktop::spec_for, macOS visual effects for HUD/Output/TaskBoard, per-monitor placement, and a native macOS NSWindow attribute layer (exact level/collectionBehavior/sharingType applied and read back in-process). State is tracked by the shell; no CGWindowList runtime probe is run.";

pub const LIMITATION_NSPANEL: &str =
    "NSPanel nonactivating style mask is not exposed by Tauri 2; a regular borderless NSWindow is used (focus best-effort).";
pub const LIMITATION_SHARING: &str =
    "sharingType is set via Tauri content_protected (true -> .none, false -> .readOnly) and confirmed by the macOS NSWindow native layer (panel_native_probe reads back level/collectionBehavior/sharingType in-process); no CGWindowList cross-check is run.";
pub const LIMITATION_VIBRANCY: &str =
    "NSVisualEffectView vibrancy is requested via Tauri WindowEffectsConfig (Liquid Glass Regular on macOS 26+ with per-kind material fallback) on macOS only for HUD/Output/TaskBoard; Draw/Point stay fully transparent with no effects and non-macOS has no vibrancy.";
pub const LIMITATION_EVENT_TAP: &str = "CGEventTap and other global input hooks are not wired.";
pub const LIMITATION_COLLECTION: &str =
    "visible_on_all_workspaces maps to NSWindowCollectionBehaviorCanJoinAllSpaces; on macOS the native layer also sets fullScreenAuxiliary/stationary/ignoresCycle and reads collectionBehavior back (non-macOS still CanJoinAllSpaces only).";
pub const LIMITATION_MULTI_DISPLAY: &str =
    "Multi-display: Draw/Point open one full-screen overlay window per display when no monitor is selected (extra labels panel-draw-m-<index>/panel-point-m-<index>), or a single window on the selected monitor from panel_monitors; HUD/Output/TaskBoard remain single-window on the selected/primary monitor. Display-arrangement changes while open are not auto-rebuilt; close and reopen to re-enumerate.";
pub const SNAPSHOT_LIMITATIONS: [&str; 6] = [
    LIMITATION_NSPANEL,
    LIMITATION_SHARING,
    LIMITATION_VIBRANCY,
    LIMITATION_EVENT_TAP,
    LIMITATION_COLLECTION,
    LIMITATION_MULTI_DISPLAY,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PanelKind {
    Hud,
    Draw,
    Point,
    TaskBoard,
    Output,
}

impl PanelKind {
    pub const ALL: [PanelKind; 5] = [
        Self::Hud,
        Self::Draw,
        Self::Point,
        Self::TaskBoard,
        Self::Output,
    ];
    pub const NAMES: [&'static str; 5] = ["hud", "draw", "point", "taskboard", "output"];

    /// Strict allowlist parse for command inputs; no arbitrary labels/paths.
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw {
            "hud" => Ok(Self::Hud),
            "draw" => Ok(Self::Draw),
            "point" => Ok(Self::Point),
            "taskboard" => Ok(Self::TaskBoard),
            "output" => Ok(Self::Output),
            _ => Err(format!(
                "unsupported panel kind; expected one of: {}",
                Self::NAMES.join(", ")
            )),
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Hud => "hud",
            Self::Draw => "draw",
            Self::Point => "point",
            Self::TaskBoard => "taskboard",
            Self::Output => "output",
        }
    }

    pub const fn window_label(self) -> &'static str {
        match self {
            Self::Hud => "panel-hud",
            Self::Draw => "panel-draw",
            Self::Point => "panel-point",
            Self::TaskBoard => "panel-taskboard",
            Self::Output => "panel-output",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Hud => "goldendive HUD",
            Self::Draw => "goldendive Draw / Overlay",
            Self::Point => "goldendive Point",
            Self::TaskBoard => "goldendive Task board",
            Self::Output => "goldendive Output card",
        }
    }

    /// Static route loaded by the existing React app (query param, no origin/path).
    pub const fn route(self) -> &'static str {
        match self {
            Self::Hud => "?panel=hud",
            Self::Draw => "?panel=draw",
            Self::Point => "?panel=point",
            Self::TaskBoard => "?panel=taskboard",
            Self::Output => "?panel=output",
        }
    }

    /// `WebviewUrl::App` path relative to the app dev/frontend URL.
    pub const fn url_path(self) -> &'static str {
        match self {
            Self::Hud => "index.html?panel=hud",
            Self::Draw => "index.html?panel=draw",
            Self::Point => "index.html?panel=point",
            Self::TaskBoard => "index.html?panel=taskboard",
            Self::Output => "index.html?panel=output",
        }
    }

    /// Map a shell panel to the closest pure gd-desktop window kind.
    /// Task board uses Dashboard (normal key/main window) because gd-desktop has
    /// no TaskBoard kind; Draw uses Draw (the overlay kind remains spec-only).
    pub const fn window_kind(self) -> WindowKind {
        match self {
            Self::Hud => WindowKind::Hud,
            Self::Draw => WindowKind::Draw,
            Self::Point => WindowKind::Point,
            Self::TaskBoard => WindowKind::Dashboard,
            Self::Output => WindowKind::Output,
        }
    }

    pub fn spec(self) -> PanelSpec {
        spec_for(self.window_kind())
    }
}

/// Safe per-display overlay window label. Only Draw/Point support an extra
/// window per display; labels are derived from the validated monitor index.
pub fn extra_window_label(kind: PanelKind, monitor_index: u32) -> Option<String> {
    if !matches!(kind, PanelKind::Draw | PanelKind::Point) || monitor_index >= 1000 {
        return None;
    }
    Some(format!("{}-m-{monitor_index}", kind.window_label()))
}

/// Deterministic macOS vibrancy effect for a panel kind. Draw/Point use `None`
/// so the full-screen overlay stays fully transparent and never obscures content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelEffect {
    /// HUD material fallback with Liquid Glass Regular on macOS 26+.
    HudWindow,
    /// Under-window material fallback with Liquid Glass Regular on macOS 26+.
    UnderWindowBackground,
    /// Window background material fallback with Liquid Glass Regular on macOS 26+.
    WindowBackground,
}

impl PanelEffect {
    /// Tauri visual-effect material used on macOS 14–15 (and as the fallback).
    pub const fn material(self) -> WindowEffect {
        match self {
            Self::HudWindow => WindowEffect::HudWindow,
            Self::UnderWindowBackground => WindowEffect::UnderWindowBackground,
            Self::WindowBackground => WindowEffect::WindowBackground,
        }
    }

    /// Tauri `WindowEffectsConfig`: Liquid Glass Regular on macOS 26+ with the
    /// per-kind `NSVisualEffectView` material fallback on macOS 14–15.
    pub fn config(self) -> WindowEffectsConfig {
        WindowEffectsConfig {
            effects: vec![WindowEffect::LiquidGlassRegular, self.material()],
            state: Some(WindowEffectState::Active),
            radius: None,
            color: None,
            interactive: false,
        }
    }
}

/// Sanitized, owned monitor geometry captured from Tauri's monitor enum.
/// `width`/`height`/`position_x`/`position_y` are physical pixels; placement
/// converts them to logical coordinates with `scale_factor`.
#[derive(Debug, Clone, PartialEq)]
pub struct MonitorGeometry {
    pub index: u32,
    pub name: Option<String>,
    pub width: u32,
    pub height: u32,
    pub position_x: i32,
    pub position_y: i32,
    pub scale_factor: f64,
    pub primary: bool,
}

/// Logical-pixel monitor rectangle used for window placement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonitorRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl MonitorGeometry {
    pub fn logical_rect(&self) -> MonitorRect {
        let scale = sanitize_scale(self.scale_factor);
        MonitorRect {
            x: f64::from(self.position_x) / scale,
            y: f64::from(self.position_y) / scale,
            width: (f64::from(self.width) / scale).max(1.0),
            height: (f64::from(self.height) / scale).max(1.0),
        }
    }

    pub fn to_dto(&self) -> PanelMonitor {
        PanelMonitor {
            index: self.index,
            name: self.name.clone(),
            width: self.width,
            height: self.height,
            scale_factor: sanitize_scale(self.scale_factor),
            position: PanelPoint {
                x: self.position_x,
                y: self.position_y,
            },
            primary: self.primary,
        }
    }
}

pub fn sanitize_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

pub fn sanitize_monitor_name(name: Option<&str>) -> Option<String> {
    let cleaned: String = name?.chars().filter(|ch| !ch.is_control()).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.chars().take(128).collect())
    }
}

/// Deterministic monitor-selection failure. An explicit out-of-range monitor
/// index is rejected (never silently redirected to another monitor).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonitorError {
    OutOfRange { requested: u32, available: usize },
}

impl fmt::Display for MonitorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfRange {
                requested,
                available,
            } => write!(
                f,
                "invalid monitor index {requested}: {available} monitor(s) available"
            ),
        }
    }
}

impl std::error::Error for MonitorError {}

/// Pick the requested monitor, or the primary/first monitor when omitted.
pub fn select_monitor(
    monitors: &[MonitorGeometry],
    requested: Option<u32>,
) -> Result<Option<&MonitorGeometry>, MonitorError> {
    match requested {
        Some(index) => monitors
            .get(index as usize)
            .map(Some)
            .ok_or(MonitorError::OutOfRange {
                requested: index,
                available: monitors.len(),
            }),
        None => Ok(monitors
            .iter()
            .find(|monitor| monitor.primary)
            .or_else(|| monitors.first())),
    }
}

/// Pure logical window placement derived from a panel plan, enumerated monitors
/// and the optional validated monitor index.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelPlacement {
    /// Selected monitor index when geometry came from an enumerated monitor.
    pub monitor_index: Option<u32>,
    /// Explicit logical x-position; `None` keeps Tauri's default placement.
    pub x: Option<f64>,
    /// Explicit logical y-position; `None` keeps Tauri's default placement.
    pub y: Option<f64>,
    /// Logical width in points.
    pub width: f64,
    /// Logical height in points.
    pub height: f64,
    /// Center using Tauri's `.center()` when no explicit position is set.
    pub center: bool,
    /// True when the window geometry matches a full monitor frame.
    pub fill_monitor: bool,
}

pub fn placement_for(
    plan: &PanelOpenPlan,
    monitors: &[MonitorGeometry],
    requested: Option<u32>,
) -> Result<PanelPlacement, MonitorError> {
    let selected = select_monitor(monitors, requested)?;
    if plan.fill_primary_monitor {
        return Ok(match selected {
            Some(monitor) => {
                let rect = monitor.logical_rect();
                PanelPlacement {
                    monitor_index: Some(monitor.index),
                    x: Some(rect.x),
                    y: Some(rect.y),
                    width: rect.width,
                    height: rect.height,
                    center: false,
                    fill_monitor: true,
                }
            }
            None => PanelPlacement {
                monitor_index: None,
                x: None,
                y: None,
                width: plan.width,
                height: plan.height,
                center: false,
                fill_monitor: false,
            },
        });
    }
    let width = plan.width;
    let height = plan.height;
    Ok(match selected {
        Some(monitor) if requested.is_some() => {
            let rect = monitor.logical_rect();
            PanelPlacement {
                monitor_index: Some(monitor.index),
                x: Some(rect.x + (rect.width - width) / 2.0),
                y: Some(rect.y + (rect.height - height) / 2.0),
                width,
                height,
                center: false,
                fill_monitor: false,
            }
        }
        _ => PanelPlacement {
            monitor_index: None,
            x: None,
            y: None,
            width,
            height,
            center: plan.center,
            fill_monitor: false,
        },
    })
}

/// Safe window-build plan derived from the panel spec. Pure and unit-tested.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelOpenPlan {
    pub kind: PanelKind,
    pub width: f64,
    pub height: f64,
    pub fill_primary_monitor: bool,
    pub center: bool,
    pub effects: Option<PanelEffect>,
    pub decorations: bool,
    pub transparent: bool,
    pub skip_taskbar: bool,
    pub visible_on_all_workspaces: bool,
    pub always_on_top: bool,
    pub focusable: bool,
    pub focused: bool,
    pub accept_first_mouse: bool,
    pub shadow: bool,
    pub resizable: bool,
    pub click_through: bool,
    pub content_protected: bool,
    pub level_exact: bool,
}

pub fn open_plan_for(kind: PanelKind) -> PanelOpenPlan {
    let spec = kind.spec();
    let always_on_top = !matches!(spec.level, PanelLevel::Normal);
    let focusable = spec.key_policy != KeyPolicy::Never;
    let content_protected = spec.sharing == SharingMode::None;
    let level_exact = cfg!(target_os = "macos")
        || matches!(
            (spec.level, always_on_top),
            (PanelLevel::Floating, true) | (PanelLevel::Normal, false)
        );
    let (width, height, fill_primary_monitor, center) = match kind {
        PanelKind::Hud => (600.0, 136.0, false, true),
        PanelKind::Draw | PanelKind::Point => (1280.0, 800.0, true, false),
        PanelKind::TaskBoard => (760.0, 440.0, false, true),
        PanelKind::Output => (560.0, 240.0, false, true),
    };
    let effects = match kind {
        PanelKind::Hud => Some(PanelEffect::HudWindow),
        PanelKind::Output => Some(PanelEffect::UnderWindowBackground),
        PanelKind::TaskBoard => Some(PanelEffect::WindowBackground),
        PanelKind::Draw | PanelKind::Point => None,
    };
    PanelOpenPlan {
        kind,
        width,
        height,
        fill_primary_monitor,
        center,
        effects,
        decorations: false,
        transparent: true,
        skip_taskbar: true,
        visible_on_all_workspaces: true,
        always_on_top,
        focusable,
        focused: false,
        accept_first_mouse: true,
        shadow: false,
        resizable: false,
        click_through: spec.click_through,
        content_protected,
        level_exact,
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PanelCapabilities {
    pub always_on_top: bool,
    pub transparent: bool,
    pub decorations_off: bool,
    pub skip_taskbar: bool,
    pub visible_on_all_workspaces: bool,
    pub focusable: bool,
    pub click_through: bool,
    pub sharing_type_via_content_protected: bool,
    pub level_exact: bool,
    pub nonactivating_panel: bool,
    pub screen_saver_level: bool,
    pub visual_effect_view: bool,
    pub multi_display: bool,
    pub event_tap: bool,
}

/// Whether Tauri window effects are actually applied for this kind on `platform`.
/// Effects are only built on macOS and only for kinds with a planned effect.
pub fn visual_effect_view_on(platform: &str, kind: PanelKind) -> bool {
    platform == "macos" && open_plan_for(kind).effects.is_some()
}

pub fn capabilities_for(kind: PanelKind) -> PanelCapabilities {
    let plan = open_plan_for(kind);
    PanelCapabilities {
        always_on_top: plan.always_on_top,
        transparent: plan.transparent,
        decorations_off: !plan.decorations,
        skip_taskbar: plan.skip_taskbar,
        visible_on_all_workspaces: plan.visible_on_all_workspaces,
        focusable: plan.focusable,
        click_through: true,
        sharing_type_via_content_protected: true,
        level_exact: plan.level_exact,
        // NSPanel nonactivating is not exposed by Tauri 2; exact level is applied
        // natively on macOS via NSWindow::setLevel.
        nonactivating_panel: false,
        screen_saver_level: cfg!(target_os = "macos")
            && matches!(
                kind.spec().level,
                PanelLevel::ScreenSaver | PanelLevel::ScreenSaverMinusOne
            ),
        visual_effect_view: cfg!(target_os = "macos") && plan.effects.is_some(),
        multi_display: desktop_window_support(),
        event_tap: false,
    }
}

pub fn limitations_for(kind: PanelKind) -> Vec<&'static str> {
    let spec = kind.spec();
    let plan = open_plan_for(kind);
    let mut out = vec![
        LIMITATION_NSPANEL,
        LIMITATION_SHARING,
        LIMITATION_VIBRANCY,
        LIMITATION_EVENT_TAP,
        LIMITATION_COLLECTION,
        LIMITATION_MULTI_DISPLAY,
    ];
    if !plan.level_exact {
        match spec.level {
            PanelLevel::ScreenSaver => out.push(
                "Requested level screenSaver is not exposed by Tauri 2; always_on_top maps to NSFloatingWindowLevel (floating) only.",
            ),
            PanelLevel::ScreenSaverMinusOne => out.push(
                "Requested level screenSaverMinusOne is not exposed by Tauri 2; always_on_top maps to NSFloatingWindowLevel (floating) only.",
            ),
            _ => out.push(
                "Requested level is not exposed by Tauri 2; always_on_top maps to NSFloatingWindowLevel (floating) only.",
            ),
        }
    }
    if spec.key_policy == KeyPolicy::Never {
        out.push(
            "focusable=false disables canBecomeKeyWindow (key policy never); NSPanel nonactivating is still not available.",
        );
    }
    match kind {
        PanelKind::Draw => out.push(
            "Draw maps to WindowKind::Draw (overlay window kind stays spec-only); full-screen geometry follows the selected monitor via open_panel(monitor=...), defaulting to the primary monitor.",
        ),
        PanelKind::Point => out.push(
            "Point is off by default; this window opens only after an explicit user request (no auto-open). Full-screen geometry follows the selected monitor via open_panel(monitor=...), defaulting to the primary monitor.",
        ),
        PanelKind::TaskBoard => out.push(
            "Task board maps to WindowKind::Dashboard (normal, key/main) because gd-desktop has no TaskBoard kind.",
        ),
        PanelKind::Hud | PanelKind::Output => {}
    }
    out
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PanelPoint {
    /// Physical x-position relative to the desktop origin.
    pub x: i32,
    /// Physical y-position relative to the desktop origin.
    pub y: i32,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PanelMonitor {
    pub index: u32,
    pub name: Option<String>,
    /// Physical pixel width reported by Tauri.
    pub width: u32,
    /// Physical pixel height reported by Tauri.
    pub height: u32,
    pub scale_factor: f64,
    /// Physical top-left position reported by Tauri.
    pub position: PanelPoint,
    pub primary: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PanelEntry {
    pub kind: &'static str,
    pub title: &'static str,
    pub window_label: &'static str,
    pub route: &'static str,
    pub spec_kind: &'static str,
    pub level: &'static str,
    pub nonactivating: bool,
    pub sharing: &'static str,
    pub key_policy: &'static str,
    pub click_through: bool,
    pub default_click_through: bool,
    pub content_protected: bool,
    pub open: bool,
    pub visible: bool,
    pub capabilities: PanelCapabilities,
    pub limitations: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PanelSnapshot {
    pub panels: Vec<PanelEntry>,
    pub open_count: usize,
    pub visible_count: usize,
    /// False for the Tauri backend: window state comes from the shell runtime.
    pub simulated: bool,
    /// False: no CGWindowList/OS-level runtime probe is run.
    pub live_probe: bool,
    pub supported: bool,
    pub platform: &'static str,
    pub event: &'static str,
    pub detail: &'static str,
    pub limitations: Vec<&'static str>,
}

/// Shell-tracked panel window state. Existence is cross-checked against Tauri's
/// window registry; visibility and click-through overrides are tracked here and
/// reconciled on command results and window destroy events.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PanelRuntimeState {
    click_through: BTreeMap<&'static str, bool>,
    open: BTreeSet<&'static str>,
    visible: BTreeSet<&'static str>,
    extra_labels: BTreeMap<&'static str, BTreeSet<String>>,
}

impl PanelRuntimeState {
    pub fn click_through_for(&self, kind: PanelKind) -> bool {
        self.click_through
            .get(kind.id())
            .copied()
            .unwrap_or(kind.spec().click_through)
    }

    pub fn set_click_through(&mut self, kind: PanelKind, value: bool) {
        self.click_through.insert(kind.id(), value);
    }

    pub fn mark_open(&mut self, kind: PanelKind) {
        self.open.insert(kind.id());
        self.visible.insert(kind.id());
    }

    pub fn mark_hidden(&mut self, kind: PanelKind) {
        self.visible.remove(kind.id());
    }

    pub fn mark_closed(&mut self, kind: PanelKind) {
        self.open.remove(kind.id());
        self.visible.remove(kind.id());
        self.click_through.remove(kind.id());
        self.extra_labels.remove(kind.id());
    }

    pub fn reset_all(&mut self) {
        self.click_through.clear();
        self.open.clear();
        self.visible.clear();
        self.extra_labels.clear();
    }

    pub fn extras(&self, kind: PanelKind) -> Vec<String> {
        self.extra_labels
            .get(kind.id())
            .map(|labels| labels.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn set_extras(&mut self, kind: PanelKind, labels: Vec<String>) {
        if labels.is_empty() {
            self.extra_labels.remove(kind.id());
        } else {
            self.extra_labels
                .insert(kind.id(), labels.into_iter().collect());
        }
    }

    pub fn remove_extra(&mut self, kind: PanelKind, label: &str) -> bool {
        let removed = self
            .extra_labels
            .get_mut(kind.id())
            .is_some_and(|labels| labels.remove(label));
        if self
            .extra_labels
            .get(kind.id())
            .is_some_and(BTreeSet::is_empty)
        {
            self.extra_labels.remove(kind.id());
        }
        removed
    }

    pub fn take_extras(&mut self, kind: PanelKind) -> Vec<String> {
        self.extra_labels
            .remove(kind.id())
            .map(|labels| labels.into_iter().collect())
            .unwrap_or_default()
    }

    pub fn all_labels(&self, kind: PanelKind) -> Vec<String> {
        let mut labels = vec![kind.window_label().to_string()];
        labels.extend(self.extras(kind));
        labels
    }

    pub fn is_open(&self, kind: PanelKind) -> bool {
        self.open.contains(kind.id())
    }

    pub fn is_visible(&self, kind: PanelKind) -> bool {
        self.visible.contains(kind.id())
    }
}

#[derive(Default)]
pub struct PanelManager {
    inner: Mutex<PanelRuntimeState>,
}

impl PanelManager {
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, PanelRuntimeState>, String> {
        self.inner
            .lock()
            .map_err(|_| "panel state lock poisoned".to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowPresence {
    pub exists: bool,
}

/// Compose the panel snapshot from shell state and a window-presence probe.
pub fn snapshot_from<F>(runtime: &PanelRuntimeState, mut probe: F) -> PanelSnapshot
where
    F: FnMut(&'static str) -> WindowPresence,
{
    let panels: Vec<PanelEntry> = PanelKind::ALL
        .iter()
        .copied()
        .map(|kind| {
            let spec = kind.spec();
            let presence = probe(kind.window_label());
            let open = presence.exists && runtime.is_open(kind);
            let visible = open && runtime.is_visible(kind);
            let click_through = if open {
                runtime.click_through_for(kind)
            } else {
                spec.click_through
            };
            PanelEntry {
                kind: kind.id(),
                title: kind.title(),
                window_label: kind.window_label(),
                route: kind.route(),
                spec_kind: kind_name(kind.window_kind()),
                level: level_name(spec.level),
                nonactivating: spec.nonactivating,
                sharing: sharing_name(spec.sharing),
                key_policy: key_policy_name(spec.key_policy),
                click_through,
                default_click_through: spec.click_through,
                content_protected: spec.sharing == SharingMode::None,
                open,
                visible,
                capabilities: capabilities_for(kind),
                limitations: limitations_for(kind),
            }
        })
        .collect();
    let open_count = panels.iter().filter(|panel| panel.open).count();
    let visible_count = panels.iter().filter(|panel| panel.visible).count();
    PanelSnapshot {
        panels,
        open_count,
        visible_count,
        simulated: false,
        live_probe: false,
        supported: desktop_window_support(),
        platform: std::env::consts::OS,
        event: PANEL_STATE_EVENT,
        detail: SNAPSHOT_DETAIL,
        limitations: SNAPSHOT_LIMITATIONS.to_vec(),
    }
}

pub fn desktop_window_support() -> bool {
    cfg!(any(
        target_os = "macos",
        target_os = "windows",
        target_os = "linux"
    ))
}

pub fn snapshot_from_app(app: &AppHandle, runtime: &PanelRuntimeState) -> PanelSnapshot {
    snapshot_from(runtime, |label| match app.get_webview_window(label) {
        Some(_) => WindowPresence { exists: true },
        None => WindowPresence { exists: false },
    })
}

fn monitor_geometry_from_tauri(monitor: &Monitor, index: u32, primary: bool) -> MonitorGeometry {
    MonitorGeometry {
        index,
        name: sanitize_monitor_name(monitor.name().map(String::as_str)),
        width: monitor.size().width,
        height: monitor.size().height,
        position_x: monitor.position().x,
        position_y: monitor.position().y,
        scale_factor: sanitize_scale(monitor.scale_factor()),
        primary,
    }
}

fn monitor_matches_primary(monitor: &Monitor, primary: &Monitor) -> bool {
    monitor.position().x == primary.position().x
        && monitor.position().y == primary.position().y
        && monitor.size().width == primary.size().width
        && monitor.size().height == primary.size().height
        && (monitor.scale_factor() - primary.scale_factor()).abs() < f64::EPSILON
}

fn collect_monitor_geometries(app: &AppHandle) -> Result<Vec<MonitorGeometry>, String> {
    let monitors = app
        .available_monitors()
        .map_err(|error| format!("failed to enumerate monitors: {error}"))?;
    let primary = app.primary_monitor().ok().flatten();
    let primary_index = primary.as_ref().and_then(|primary| {
        monitors
            .iter()
            .position(|monitor| monitor_matches_primary(monitor, primary))
    });
    Ok(monitors
        .iter()
        .enumerate()
        .map(|(index, monitor)| {
            monitor_geometry_from_tauri(monitor, index as u32, primary_index == Some(index))
        })
        .collect())
}

fn resolve_panel_placement(
    app: &AppHandle,
    kind: PanelKind,
    plan: &PanelOpenPlan,
    requested: Option<u32>,
) -> Result<PanelPlacement, String> {
    let map_error = |error: MonitorError| format!("failed to place panel '{}': {error}", kind.id());
    match collect_monitor_geometries(app) {
        Ok(monitors) => placement_for(plan, &monitors, requested).map_err(map_error),
        Err(error) if requested.is_some() => {
            Err(format!("failed to place panel '{}': {error}", kind.id()))
        }
        Err(_) => {
            // Preserve the primary-monitor behavior when enumeration fails.
            if let Some(primary) = app.primary_monitor().ok().flatten() {
                let geometry = monitor_geometry_from_tauri(&primary, 0, true);
                placement_for(plan, &[geometry], None).map_err(map_error)
            } else {
                placement_for(plan, &[], None).map_err(map_error)
            }
        }
    }
}

fn build_panel_window(
    app: &AppHandle,
    kind: PanelKind,
    plan: &PanelOpenPlan,
    placement: &PanelPlacement,
    label: &str,
) -> Result<WebviewWindow, String> {
    let url = WebviewUrl::App(kind.url_path().into());
    let title = if label == kind.window_label() {
        kind.title().to_string()
    } else {
        format!("{} · {}", kind.title(), label)
    };
    let mut builder = WebviewWindowBuilder::new(app, label, url)
        .title(title)
        .decorations(plan.decorations)
        .transparent(plan.transparent)
        .always_on_top(plan.always_on_top)
        .visible_on_all_workspaces(plan.visible_on_all_workspaces)
        .skip_taskbar(plan.skip_taskbar)
        .resizable(plan.resizable)
        .focusable(plan.focusable)
        .focused(plan.focused)
        .accept_first_mouse(plan.accept_first_mouse)
        .shadow(plan.shadow)
        .content_protected(plan.content_protected)
        .visible(false);

    #[cfg(target_os = "macos")]
    if let Some(effect) = plan.effects {
        builder = builder.effects(effect.config());
    }

    builder = builder.inner_size(placement.width, placement.height);
    if let (Some(x), Some(y)) = (placement.x, placement.y) {
        builder = builder.position(x, y);
    } else if placement.center {
        builder = builder.center();
    }

    builder
        .build()
        .map_err(|error| format!("failed to create panel window '{label}': {error}"))
}

fn apply_placement(window: &WebviewWindow, placement: &PanelPlacement) -> tauri::Result<()> {
    window.set_size(LogicalSize::new(placement.width, placement.height))?;
    if let (Some(x), Some(y)) = (placement.x, placement.y) {
        window.set_position(LogicalPosition::new(x, y))?;
    }
    Ok(())
}

fn main_is_focused(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .and_then(|window| window.is_focused().ok())
        .unwrap_or(false)
}

/// Best-effort nonactivating behavior: Tauri cannot set the NSPanel nonactivating
/// style mask, so after showing a nonactivating panel return focus to the main
/// window when main had focus before the command.
fn restore_main_focus_if_needed(app: &AppHandle, kind: PanelKind, main_was_focused: bool) {
    if !main_was_focused || !kind.spec().nonactivating {
        return;
    }
    if let Some(main) = app.get_webview_window("main") {
        if let Err(error) = main.set_focus() {
            log::warn!(
                "failed to restore focus to main window after opening panel '{}': {error}",
                kind.id()
            );
        }
    }
}

fn attach_panel_events(app: &AppHandle, window: &WebviewWindow, kind: PanelKind, label: String) {
    let app = app.clone();
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            if let Some(manager) = app.try_state::<PanelManager>() {
                let mut orphan_extras = Vec::new();
                if let Ok(mut runtime) = manager.lock() {
                    if label == kind.window_label() {
                        runtime.mark_closed(kind);
                        orphan_extras = runtime.take_extras(kind);
                    } else {
                        runtime.remove_extra(kind, &label);
                    }
                    let snapshot = snapshot_from_app(&app, &runtime);
                    drop(runtime);
                    emit_panel_state(&app, &snapshot);
                }
                for extra in orphan_extras {
                    if let Some(window) = app.get_webview_window(&extra) {
                        let _ = window.destroy();
                    }
                }
            }
        }
    });
}

pub fn emit_panel_state(app: &AppHandle, snapshot: &PanelSnapshot) {
    if let Err(error) = app.emit(PANEL_STATE_EVENT, snapshot) {
        log::warn!("failed to emit {PANEL_STATE_EVENT}: {error}");
    }
}

/// Explicit cleanup on app exit (and when the main window is destroyed).
pub fn cleanup_panels(app: &AppHandle) {
    for kind in PanelKind::ALL {
        let mut labels = vec![kind.window_label().to_string()];
        if let Some(manager) = app.try_state::<PanelManager>() {
            if let Ok(runtime) = manager.lock() {
                labels.extend(runtime.extras(kind));
            }
        }
        for label in labels {
            if let Some(window) = app.get_webview_window(&label) {
                if let Err(error) = window.destroy() {
                    log::warn!("failed to destroy panel window '{label}': {error}");
                }
            }
        }
    }
    if let Some(manager) = app.try_state::<PanelManager>() {
        if let Ok(mut runtime) = manager.lock() {
            runtime.reset_all();
        }
    }
}

/// Close panel windows when the main window is destroyed so the app can exit and
/// no orphan panels remain.
pub fn install_main_cleanup(app: &AppHandle) {
    let Some(main) = app.get_webview_window("main") else {
        return;
    };
    let handle = app.clone();
    main.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            cleanup_panels(&handle);
        }
    });
}

/// Tauri command: tracked panel window state (open/visible/click-through/specs).
#[tauri::command]
pub fn panel_state(
    app: AppHandle,
    manager: State<'_, PanelManager>,
) -> Result<PanelSnapshot, String> {
    let runtime = manager.lock()?;
    Ok(snapshot_from_app(&app, &runtime))
}

/// Tauri command: sanitized monitor list for UI/diagnostic monitor selection.
/// `width`/`height` and `position` are physical pixels; `scale_factor` maps them
/// to logical coordinates used for panel placement.
#[tauri::command]
pub fn panel_monitors(app: AppHandle) -> Result<Vec<PanelMonitor>, String> {
    let monitors = collect_monitor_geometries(&app)?;
    Ok(monitors.iter().map(MonitorGeometry::to_dto).collect())
}

/// Tauri command: create or show a secondary panel window from the allowlist.
/// `monitor` optionally selects a validated monitor index from `panel_monitors`;
/// for Draw/Point, omitting `monitor` opens one full-screen overlay window per
/// display; other panel kinds default to the primary monitor.
#[tauri::command]
pub fn open_panel(
    app: AppHandle,
    manager: State<'_, PanelManager>,
    kind: String,
    monitor: Option<u32>,
) -> Result<PanelSnapshot, String> {
    let kind = PanelKind::parse(&kind)?;
    let plan = open_plan_for(kind);
    if matches!(kind, PanelKind::Draw | PanelKind::Point) && monitor.is_none() {
        if let Ok(monitors) = collect_monitor_geometries(&app) {
            if monitors.len() > 1 {
                return open_panel_all_displays(app, manager, kind, &plan, &monitors);
            }
        }
    }
    open_panel_single(app, manager, kind, &plan, monitor)
}

fn destroy_window_labels(app: &AppHandle, labels: &[String]) {
    for label in labels {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.destroy();
        }
    }
}

fn open_panel_all_displays(
    app: AppHandle,
    manager: State<'_, PanelManager>,
    kind: PanelKind,
    plan: &PanelOpenPlan,
    monitors: &[MonitorGeometry],
) -> Result<PanelSnapshot, String> {
    let (click_through, old_extras, main_was_focused) = {
        let runtime = manager.lock()?;
        (
            runtime.click_through_for(kind),
            runtime.extras(kind),
            main_is_focused(&app),
        )
    };
    let primary_index = monitors
        .iter()
        .find(|monitor| monitor.primary)
        .map(|monitor| monitor.index)
        .unwrap_or_else(|| monitors.first().map(|monitor| monitor.index).unwrap_or(0));
    let mut desired: Vec<(String, bool, PanelPlacement)> = Vec::new();
    for monitor in monitors {
        let placement = placement_for(plan, monitors, Some(monitor.index))
            .map_err(|error| format!("failed to place panel '{}': {error}", kind.id()))?;
        let is_base = monitor.index == primary_index;
        let label = if is_base {
            kind.window_label().to_string()
        } else {
            extra_window_label(kind, monitor.index).ok_or_else(|| {
                format!(
                    "monitor index {} cannot be represented as an overlay window label",
                    monitor.index
                )
            })?
        };
        desired.push((label, is_base, placement));
    }
    let desired_labels: BTreeSet<String> =
        desired.iter().map(|(label, _, _)| label.clone()).collect();
    let obsolete: Vec<String> = old_extras
        .into_iter()
        .filter(|label| !desired_labels.contains(label))
        .collect();
    destroy_window_labels(&app, &obsolete);

    let mut created = Vec::new();
    let mut new_extras = Vec::new();
    for (label, is_base, placement) in &desired {
        let (window, was_created) = match app.get_webview_window(label) {
            Some(window) => (window, false),
            None => {
                let window = match build_panel_window(&app, kind, plan, placement, label) {
                    Ok(window) => window,
                    Err(error) => {
                        destroy_window_labels(&app, &created);
                        return Err(error);
                    }
                };
                attach_panel_events(&app, &window, kind, label.clone());
                created.push(label.clone());
                (window, true)
            }
        };
        if !is_base {
            new_extras.push(label.clone());
        }
        let step = (|| -> Result<(), String> {
            apply_placement(&window, placement).map_err(|error| {
                format!(
                    "failed to apply monitor placement for panel '{}' on {label}: {error}",
                    kind.id()
                )
            })?;
            window.set_content_protected(plan.content_protected).map_err(|error| {
                format!(
                    "failed to apply sharingType/content_protected for panel '{}' on {label}: {error}",
                    kind.id()
                )
            })?;
            window
                .set_ignore_cursor_events(click_through)
                .map_err(|error| {
                    format!(
                        "failed to apply click-through for panel '{}' on {label}: {error}",
                        kind.id()
                    )
                })?;
            window.show().map_err(|error| {
                format!("failed to show panel '{}' on {label}: {error}", kind.id())
            })?;
            if *is_base {
                crate::panel_native::apply_panel_native(&app, kind).map_err(|error| {
                    format!(
                        "failed to apply native window attributes for panel '{}' on {label}: {error}",
                        kind.id()
                    )
                })?;
            } else {
                crate::panel_native::apply_panel_native_label(&app, kind, label.clone()).map_err(
                    |error| {
                        format!(
                            "failed to apply native window attributes for panel '{}' on {label}: {error}",
                            kind.id()
                        )
                    },
                )?;
            }
            let _ = was_created;
            Ok(())
        })();
        if let Err(error) = step {
            destroy_window_labels(&app, &created);
            return Err(error);
        }
    }

    let mut runtime = manager.lock()?;
    runtime.set_extras(kind, new_extras);
    runtime.mark_open(kind);
    restore_main_focus_if_needed(&app, kind, main_was_focused);
    let snapshot = snapshot_from_app(&app, &runtime);
    drop(runtime);
    emit_panel_state(&app, &snapshot);
    Ok(snapshot)
}

fn open_panel_single(
    app: AppHandle,
    manager: State<'_, PanelManager>,
    kind: PanelKind,
    plan: &PanelOpenPlan,
    monitor: Option<u32>,
) -> Result<PanelSnapshot, String> {
    let placement = resolve_panel_placement(&app, kind, plan, monitor)?;
    // A single-monitor open replaces any previous all-displays overlay windows.
    let previous_extras = {
        let runtime = manager.lock()?;
        runtime.extras(kind)
    };
    destroy_window_labels(&app, &previous_extras);
    let mut runtime = manager.lock()?;
    let click_through = runtime.click_through_for(kind);
    let main_was_focused = main_is_focused(&app);

    let (window, created) = match app.get_webview_window(kind.window_label()) {
        Some(window) => (window, false),
        None => {
            let window = build_panel_window(&app, kind, plan, &placement, kind.window_label())?;
            attach_panel_events(&app, &window, kind, kind.window_label().to_string());
            (window, true)
        }
    };

    if !created && monitor.is_some() {
        if let Err(error) = apply_placement(&window, &placement) {
            drop(runtime);
            return Err(format!(
                "failed to apply monitor placement for panel '{}': {error}",
                kind.id()
            ));
        }
    }

    if let Err(error) = window.set_content_protected(plan.content_protected) {
        drop(runtime);
        if created {
            let _ = window.destroy();
        }
        return Err(format!(
            "failed to apply sharingType/content_protected for panel '{}': {error}",
            kind.id()
        ));
    }
    if let Err(error) = window.set_ignore_cursor_events(click_through) {
        drop(runtime);
        if created {
            let _ = window.destroy();
        }
        return Err(format!(
            "failed to apply click-through for panel '{}': {error}",
            kind.id()
        ));
    }
    if let Err(error) = window.show() {
        drop(runtime);
        if created {
            let _ = window.destroy();
        }
        return Err(format!("failed to show panel '{}': {error}", kind.id()));
    }
    if let Err(error) = crate::panel_native::apply_panel_native(&app, kind) {
        drop(runtime);
        if created {
            let _ = window.destroy();
        }
        return Err(format!(
            "failed to apply native window attributes for panel '{}': {error}",
            kind.id()
        ));
    }

    runtime.set_extras(kind, Vec::new());
    runtime.mark_open(kind);
    restore_main_focus_if_needed(&app, kind, main_was_focused);
    let snapshot = snapshot_from_app(&app, &runtime);
    drop(runtime);
    emit_panel_state(&app, &snapshot);
    Ok(snapshot)
}

/// Tauri command: destroy a panel window and reset its click-through override.
#[tauri::command]
pub fn close_panel(
    app: AppHandle,
    manager: State<'_, PanelManager>,
    kind: String,
) -> Result<PanelSnapshot, String> {
    let kind = PanelKind::parse(&kind)?;
    let extras = {
        let runtime = manager.lock()?;
        runtime.extras(kind)
    };
    if let Some(window) = app.get_webview_window(kind.window_label()) {
        if let Err(error) = window.destroy() {
            return Err(format!("failed to close panel '{}': {error}", kind.id()));
        }
    }
    destroy_window_labels(&app, &extras);
    let mut runtime = manager.lock()?;
    runtime.mark_closed(kind);
    let snapshot = snapshot_from_app(&app, &runtime);
    drop(runtime);
    emit_panel_state(&app, &snapshot);
    Ok(snapshot)
}

/// Tauri command: hide all open panel windows (they stay alive; open_panel shows).
#[tauri::command]
pub fn hide_panels(
    app: AppHandle,
    manager: State<'_, PanelManager>,
) -> Result<PanelSnapshot, String> {
    let mut runtime = manager.lock()?;
    let mut failures = Vec::new();
    for kind in PanelKind::ALL {
        match app.get_webview_window(kind.window_label()) {
            Some(window) => match window.hide() {
                Ok(()) => runtime.mark_hidden(kind),
                Err(error) => failures.push(format!("{}: {error}", kind.id())),
            },
            None => runtime.mark_hidden(kind),
        }
        for extra in runtime.extras(kind) {
            if let Some(window) = app.get_webview_window(&extra) {
                if let Err(error) = window.hide() {
                    failures.push(format!("{extra}: {error}"));
                }
            }
        }
    }
    let snapshot = snapshot_from_app(&app, &runtime);
    drop(runtime);
    emit_panel_state(&app, &snapshot);
    if failures.is_empty() {
        Ok(snapshot)
    } else {
        Err(format!("failed to hide panels: {}", failures.join("; ")))
    }
}

/// Tauri command: toggle click-through (`set_ignore_cursor_events`) for an open
/// panel window. `id` is validated against the panel allowlist.
#[tauri::command]
pub fn set_panel_click_through(
    app: AppHandle,
    manager: State<'_, PanelManager>,
    id: String,
    click_through: bool,
) -> Result<PanelSnapshot, String> {
    let kind = PanelKind::parse(&id)?;
    let mut runtime = manager.lock()?;
    if !runtime.is_open(kind) {
        return Err(format!(
            "panel '{}' is not open; open it before changing click-through",
            kind.id()
        ));
    }
    let Some(window) = app.get_webview_window(kind.window_label()) else {
        runtime.mark_closed(kind);
        let snapshot = snapshot_from_app(&app, &runtime);
        drop(runtime);
        emit_panel_state(&app, &snapshot);
        return Err(format!(
            "panel '{}' window is missing; reopen it before changing click-through",
            kind.id()
        ));
    };
    if let Err(error) = window.set_ignore_cursor_events(click_through) {
        return Err(format!(
            "failed to set click-through for panel '{}': {error}",
            kind.id()
        ));
    }
    for extra in runtime.extras(kind) {
        if let Some(window) = app.get_webview_window(&extra) {
            if let Err(error) = window.set_ignore_cursor_events(click_through) {
                return Err(format!(
                    "failed to set click-through for panel '{}' on {extra}: {error}",
                    kind.id()
                ));
            }
        }
    }
    runtime.set_click_through(kind, click_through);
    let snapshot = snapshot_from_app(&app, &runtime);
    drop(runtime);
    emit_panel_state(&app, &snapshot);
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn presence_for(open: &[PanelKind]) -> impl FnMut(&'static str) -> WindowPresence {
        let map: BTreeSet<&'static str> = open.iter().map(|kind| kind.window_label()).collect();
        move |label: &'static str| WindowPresence {
            exists: map.contains(label),
        }
    }

    #[test]
    fn panel_kind_allowlist_rejects_arbitrary_labels_paths_and_unknown_kinds() {
        for (raw, expected) in [
            ("hud", PanelKind::Hud),
            ("draw", PanelKind::Draw),
            ("point", PanelKind::Point),
            ("taskboard", PanelKind::TaskBoard),
            ("output", PanelKind::Output),
        ] {
            assert_eq!(PanelKind::parse(raw).expect("valid panel kind"), expected);
        }
        for raw in [
            "",
            "overlay",
            "HUD",
            "panel-hud",
            "../main",
            "/tmp/x",
            "hud\n",
            "hud,draw",
            "task-board",
            "dashboard",
        ] {
            let error = PanelKind::parse(raw).expect_err("must reject");
            assert!(error.contains("unsupported panel kind"), "raw={raw:?}");
            assert!(error.contains("hud, draw, point, taskboard, output"));
        }
    }

    #[test]
    fn panel_ids_labels_titles_routes_and_url_paths_are_static_and_unique() {
        let mut labels = BTreeSet::new();
        let mut ids = BTreeSet::new();
        for kind in PanelKind::ALL {
            assert!(ids.insert(kind.id()));
            assert!(labels.insert(kind.window_label()));
            assert_eq!(kind.window_label(), format!("panel-{}", kind.id()));
            assert_eq!(kind.route(), format!("?panel={}", kind.id()));
            assert_eq!(kind.url_path(), format!("index.html?panel={}", kind.id()));
            assert!(kind.title().starts_with("goldendive "));
        }
        assert_eq!(ids.len(), 5);
    }

    #[test]
    fn mappings_use_gd_desktop_spec_defaults() {
        assert_eq!(PanelKind::Hud.window_kind(), WindowKind::Hud);
        assert_eq!(PanelKind::Draw.window_kind(), WindowKind::Draw);
        assert_eq!(PanelKind::Point.window_kind(), WindowKind::Point);
        // gd-desktop has no TaskBoard kind; Dashboard is the normal-window proxy.
        assert_eq!(PanelKind::TaskBoard.window_kind(), WindowKind::Dashboard);
        assert_eq!(PanelKind::Output.window_kind(), WindowKind::Output);

        let draw = open_plan_for(PanelKind::Draw);
        assert!(draw.click_through, "draw overlay defaults click-through");
        assert!(draw.content_protected, "draw sharingType .none");
        assert!(draw.always_on_top);
        assert!(!draw.focusable, "draw key policy never");
        assert!(!draw.decorations && draw.transparent && draw.skip_taskbar);
        assert!(draw.visible_on_all_workspaces);
        assert!(!draw.focused);
        assert!(draw.accept_first_mouse);
        assert!(draw.fill_primary_monitor);
        assert_eq!(draw.effects, None, "draw stays transparent without effects");
        assert_eq!(
            draw.level_exact,
            cfg!(target_os = "macos"),
            "exact screenSaver-1 level is applied natively on macOS; Tauri-only approximation elsewhere"
        );

        let point = open_plan_for(PanelKind::Point);
        assert!(point.click_through);
        assert!(point.content_protected);
        assert!(point.always_on_top);
        assert!(!point.focusable);
        assert_eq!(
            point.effects, None,
            "point stays transparent without effects"
        );
        assert_eq!(point.level_exact, cfg!(target_os = "macos"));

        let hud = open_plan_for(PanelKind::Hud);
        assert!(!hud.click_through);
        assert!(!hud.content_protected, "hud conservative readOnly");
        assert!(hud.always_on_top);
        assert!(hud.focusable, "whenClicked can become key best-effort");
        assert!(hud.level_exact, "floating maps to always_on_top");
        assert_eq!(hud.effects, Some(PanelEffect::HudWindow));

        let output = open_plan_for(PanelKind::Output);
        assert!(output.click_through);
        assert!(!output.content_protected, "output conservative readOnly");
        assert!(output.always_on_top && output.focusable && output.level_exact);
        assert_eq!(output.effects, Some(PanelEffect::UnderWindowBackground));

        let board = open_plan_for(PanelKind::TaskBoard);
        assert!(!board.click_through);
        assert!(!board.content_protected, "dashboard readOnly");
        assert!(!board.always_on_top && board.focusable && board.level_exact);
        assert!(!board.fill_primary_monitor);
        assert_eq!(board.effects, Some(PanelEffect::WindowBackground));
    }

    #[test]
    fn capabilities_report_implemented_and_limited_properties_honestly() {
        let hud = capabilities_for(PanelKind::Hud);
        assert!(hud.always_on_top && hud.transparent && hud.decorations_off);
        assert!(hud.skip_taskbar && hud.visible_on_all_workspaces && hud.focusable);
        assert!(hud.click_through && hud.sharing_type_via_content_protected);
        assert!(hud.level_exact);
        assert!(!hud.nonactivating_panel);
        assert!(!hud.screen_saver_level);
        assert_eq!(
            hud.visual_effect_view,
            visual_effect_view_on(std::env::consts::OS, PanelKind::Hud)
        );
        assert_eq!(hud.visual_effect_view, cfg!(target_os = "macos"));
        assert_eq!(hud.multi_display, desktop_window_support());
        assert!(!hud.event_tap);

        let point = capabilities_for(PanelKind::Point);
        assert_eq!(point.level_exact, cfg!(target_os = "macos"));
        assert!(!point.focusable);
        assert!(!point.nonactivating_panel);
        assert_eq!(point.screen_saver_level, cfg!(target_os = "macos"));
        assert!(!point.visual_effect_view, "point has no visual effect");
        let board = capabilities_for(PanelKind::TaskBoard);
        assert!(!board.always_on_top);
        assert!(board.level_exact);
        assert_eq!(
            board.visual_effect_view,
            visual_effect_view_on(std::env::consts::OS, PanelKind::TaskBoard)
        );
    }

    #[test]
    fn limitations_name_nspanel_level_sharing_vibrancy_and_event_tap() {
        for kind in PanelKind::ALL {
            let limits = limitations_for(kind);
            let joined = limits.join(" ");
            assert!(joined.contains("NSPanel nonactivating"));
            assert!(joined.contains("content_protected"));
            assert!(joined.contains("NSVisualEffectView"));
            assert!(joined.contains("CGEventTap"));
            assert!(joined.contains("CanJoinAllSpaces"));
            assert!(joined.contains("Multi-display"));
            assert!(joined.contains("panel_monitors"));
        }
        let draw = limitations_for(PanelKind::Draw).join(" ");
        #[cfg(not(target_os = "macos"))]
        assert!(draw.contains("screenSaverMinusOne"));
        #[cfg(target_os = "macos")]
        {
            assert!(draw.contains("panel_native_probe"));
            assert!(draw.contains("fullScreenAuxiliary"));
        }
        assert!(draw.contains("primary monitor"));
        assert!(draw.contains("selected monitor"));
        let point = limitations_for(PanelKind::Point).join(" ");
        #[cfg(not(target_os = "macos"))]
        assert!(point.contains("screenSaver"));
        assert!(point.contains("off by default"));
        let board = limitations_for(PanelKind::TaskBoard).join(" ");
        assert!(board.contains("WindowKind::Dashboard"));
        let hud = limitations_for(PanelKind::Hud).join(" ");
        assert!(!hud.contains("screenSaver"));
    }

    #[test]
    fn initial_snapshot_has_all_panels_closed_and_point_off_by_default() {
        let snapshot = snapshot_from(&PanelRuntimeState::default(), presence_for(&[]));
        assert_eq!(snapshot.panels.len(), 5);
        assert_eq!(
            snapshot
                .panels
                .iter()
                .map(|panel| panel.kind)
                .collect::<Vec<_>>(),
            vec!["hud", "draw", "point", "taskboard", "output"]
        );
        assert_eq!(snapshot.open_count, 0);
        assert_eq!(snapshot.visible_count, 0);
        assert!(!snapshot.simulated);
        assert!(!snapshot.live_probe, "no CGWindowList runtime probe");
        assert_eq!(snapshot.supported, desktop_window_support());
        assert_eq!(snapshot.platform, std::env::consts::OS);
        assert_eq!(snapshot.event, PANEL_STATE_EVENT);
        assert_eq!(snapshot.limitations.len(), 6);
        let by_kind = |kind: &str| {
            snapshot
                .panels
                .iter()
                .find(|panel| panel.kind == kind)
                .expect("panel present")
        };
        assert!(snapshot
            .panels
            .iter()
            .all(|panel| !panel.open && !panel.visible));
        assert!(!by_kind("point").open);
        assert!(by_kind("point").default_click_through);
        assert!(by_kind("draw").default_click_through);
        assert!(by_kind("output").default_click_through);
        assert!(!by_kind("hud").default_click_through);
        assert!(!by_kind("taskboard").default_click_through);
        assert!(by_kind("draw").content_protected);
        assert!(by_kind("point").content_protected);
        assert!(!by_kind("hud").content_protected);
        assert_eq!(by_kind("taskboard").spec_kind, "dashboard");
        assert_eq!(by_kind("draw").level, "screenSaverMinusOne");
    }

    #[test]
    fn snapshot_tracks_open_visible_and_click_through_overrides() {
        let mut runtime = PanelRuntimeState::default();
        runtime.mark_open(PanelKind::Hud);
        runtime.set_click_through(PanelKind::Hud, true);
        let snapshot = snapshot_from(&runtime, presence_for(&[PanelKind::Hud]));
        let hud = snapshot
            .panels
            .iter()
            .find(|panel| panel.kind == "hud")
            .expect("hud present");
        assert!(hud.open && hud.visible);
        assert!(hud.click_through);
        assert!(!hud.default_click_through);
        assert_eq!(snapshot.open_count, 1);
        assert_eq!(snapshot.visible_count, 1);

        runtime.mark_hidden(PanelKind::Hud);
        let hidden = snapshot_from(&runtime, presence_for(&[PanelKind::Hud]));
        let hud = hidden
            .panels
            .iter()
            .find(|panel| panel.kind == "hud")
            .expect("hud present");
        assert!(hud.open);
        assert!(!hud.visible);
        assert_eq!(hidden.open_count, 1);
        assert_eq!(hidden.visible_count, 0);

        runtime.mark_closed(PanelKind::Hud);
        let closed = snapshot_from(&runtime, presence_for(&[]));
        let hud = closed
            .panels
            .iter()
            .find(|panel| panel.kind == "hud")
            .expect("hud present");
        assert!(!hud.open && !hud.visible);
        // Closing resets the override back to the safe spec default.
        assert!(!hud.click_through);
        assert!(!hud.default_click_through);
    }

    #[test]
    fn presence_missing_for_tracked_window_reports_closed() {
        let mut runtime = PanelRuntimeState::default();
        runtime.mark_open(PanelKind::Output);
        let snapshot = snapshot_from(&runtime, presence_for(&[]));
        let output = snapshot
            .panels
            .iter()
            .find(|panel| panel.kind == "output")
            .expect("output present");
        assert!(!output.open);
        assert!(!output.visible);
        assert_eq!(snapshot.open_count, 0);
    }

    #[test]
    fn extra_window_labels_only_allow_validated_overlay_monitor_indices() {
        assert_eq!(
            extra_window_label(PanelKind::Draw, 1).as_deref(),
            Some("panel-draw-m-1")
        );
        assert_eq!(
            extra_window_label(PanelKind::Point, 2).as_deref(),
            Some("panel-point-m-2")
        );
        assert_eq!(extra_window_label(PanelKind::Draw, 1000), None);
        assert_eq!(extra_window_label(PanelKind::Point, u32::MAX), None);
        for kind in [PanelKind::Hud, PanelKind::TaskBoard, PanelKind::Output] {
            assert_eq!(extra_window_label(kind, 1), None);
        }
    }

    #[test]
    fn runtime_tracks_per_display_extras_and_clears_them() {
        let mut runtime = PanelRuntimeState::default();
        runtime.mark_open(PanelKind::Draw);
        runtime.set_extras(
            PanelKind::Draw,
            vec!["panel-draw-m-1".into(), "panel-draw-m-2".into()],
        );
        assert_eq!(
            runtime.extras(PanelKind::Draw),
            vec!["panel-draw-m-1".to_string(), "panel-draw-m-2".to_string()]
        );
        assert_eq!(
            runtime.all_labels(PanelKind::Draw),
            vec![
                "panel-draw".to_string(),
                "panel-draw-m-1".to_string(),
                "panel-draw-m-2".to_string()
            ]
        );
        assert!(runtime.remove_extra(PanelKind::Draw, "panel-draw-m-1"));
        assert!(!runtime.remove_extra(PanelKind::Draw, "panel-draw-m-1"));
        assert_eq!(runtime.extras(PanelKind::Draw), vec!["panel-draw-m-2"]);
        runtime.mark_hidden(PanelKind::Draw);
        assert!(!runtime.is_visible(PanelKind::Draw));
        assert_eq!(runtime.extras(PanelKind::Draw).len(), 1);
        let taken = runtime.take_extras(PanelKind::Draw);
        assert_eq!(taken, vec!["panel-draw-m-2"]);
        assert!(runtime.extras(PanelKind::Draw).is_empty());
        runtime.set_extras(PanelKind::Point, vec!["panel-point-m-4".into()]);
        runtime.mark_closed(PanelKind::Point);
        assert!(runtime.extras(PanelKind::Point).is_empty());
        runtime.set_extras(PanelKind::Draw, vec!["panel-draw-m-3".into()]);
        runtime.reset_all();
        assert!(runtime.extras(PanelKind::Draw).is_empty());
        assert!(!runtime.is_open(PanelKind::Draw));
    }

    #[test]
    fn runtime_state_is_idempotent_and_resettable() {
        let mut runtime = PanelRuntimeState::default();
        assert!(runtime.click_through_for(PanelKind::Draw));
        assert!(!runtime.click_through_for(PanelKind::Hud));
        runtime.set_click_through(PanelKind::Draw, false);
        assert!(!runtime.click_through_for(PanelKind::Draw));
        runtime.mark_open(PanelKind::Draw);
        runtime.mark_open(PanelKind::Draw);
        assert!(runtime.is_open(PanelKind::Draw));
        assert!(runtime.is_visible(PanelKind::Draw));
        runtime.mark_closed(PanelKind::Draw);
        runtime.mark_closed(PanelKind::Draw);
        assert!(!runtime.is_open(PanelKind::Draw));
        assert!(runtime.click_through_for(PanelKind::Draw));

        runtime.mark_open(PanelKind::Point);
        runtime.set_click_through(PanelKind::Point, false);
        runtime.reset_all();
        assert!(!runtime.is_open(PanelKind::Point));
        assert!(runtime.click_through_for(PanelKind::Point));
    }

    #[test]
    fn snapshot_serializes_with_camel_case_contract_keys() {
        let mut runtime = PanelRuntimeState::default();
        runtime.mark_open(PanelKind::Draw);
        runtime.set_click_through(PanelKind::Draw, false);
        let snapshot = snapshot_from(&runtime, presence_for(&[PanelKind::Draw]));
        let value = serde_json::to_value(&snapshot).expect("snapshot json");
        assert_eq!(value["openCount"], 1);
        assert_eq!(value["visibleCount"], 1);
        assert_eq!(value["liveProbe"], false);
        assert_eq!(value["simulated"], false);
        assert_eq!(value["event"], "panel://state");
        let draw = value["panels"]
            .as_array()
            .expect("panels array")
            .iter()
            .find(|panel| panel["kind"] == "draw")
            .expect("draw entry");
        assert_eq!(draw["windowLabel"], "panel-draw");
        assert_eq!(draw["specKind"], "draw");
        assert_eq!(draw["keyPolicy"], "never");
        assert_eq!(draw["clickThrough"], false);
        assert_eq!(draw["defaultClickThrough"], true);
        assert_eq!(draw["contentProtected"], true);
        assert_eq!(draw["route"], "?panel=draw");
        assert_eq!(draw["open"], true);
        assert_eq!(draw["visible"], true);
        assert_eq!(draw["capabilities"]["decorationsOff"], true);
        assert_eq!(draw["capabilities"]["sharingTypeViaContentProtected"], true);
        assert_eq!(
            draw["capabilities"]["levelExact"],
            cfg!(target_os = "macos")
        );
        assert_eq!(draw["capabilities"]["nonactivatingPanel"], false);
        assert_eq!(
            draw["capabilities"]["screenSaverLevel"],
            cfg!(target_os = "macos")
        );
        assert_eq!(draw["capabilities"]["visualEffectView"], false);
        assert_eq!(
            draw["capabilities"]["multiDisplay"],
            desktop_window_support()
        );
        assert_eq!(draw["capabilities"]["eventTap"], false);
        let hud = value["panels"]
            .as_array()
            .expect("panels array")
            .iter()
            .find(|panel| panel["kind"] == "hud")
            .expect("hud entry");
        assert_eq!(
            hud["capabilities"]["visualEffectView"],
            cfg!(target_os = "macos")
        );
        assert!(draw["limitations"]
            .as_array()
            .expect("limitations")
            .iter()
            .any(|item| item.as_str().unwrap_or("").contains("NSPanel")));
        assert!(draw["limitations"]
            .as_array()
            .expect("limitations")
            .iter()
            .any(|item| item.as_str().unwrap_or("").contains("Multi-display")));
    }

    #[test]
    fn spec_for_is_the_single_source_of_truth() {
        for kind in PanelKind::ALL {
            let spec = kind.spec();
            let plan = open_plan_for(kind);
            assert_eq!(plan.click_through, spec.click_through);
            assert_eq!(plan.content_protected, spec.sharing == SharingMode::None);
            assert_eq!(plan.focusable, spec.key_policy != KeyPolicy::Never);
            assert_eq!(plan.always_on_top, spec.level != PanelLevel::Normal);
            assert_eq!(spec, spec_for(kind.window_kind()));
        }
    }

    fn monitor(
        index: u32,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        scale: f64,
        primary: bool,
    ) -> MonitorGeometry {
        MonitorGeometry {
            index,
            name: Some(format!("Display {index}")),
            width,
            height,
            position_x: x,
            position_y: y,
            scale_factor: scale,
            primary,
        }
    }

    fn two_monitors() -> Vec<MonitorGeometry> {
        vec![
            monitor(0, 0, 0, 2560, 1600, 2.0, true),
            monitor(1, 2560, 0, 3840, 2160, 2.0, false),
        ]
    }

    #[test]
    fn effects_are_deterministic_per_panel_kind_and_skip_overlays() {
        assert_eq!(
            open_plan_for(PanelKind::Hud).effects,
            Some(PanelEffect::HudWindow)
        );
        assert_eq!(
            open_plan_for(PanelKind::Output).effects,
            Some(PanelEffect::UnderWindowBackground)
        );
        assert_eq!(
            open_plan_for(PanelKind::TaskBoard).effects,
            Some(PanelEffect::WindowBackground)
        );
        assert_eq!(open_plan_for(PanelKind::Draw).effects, None);
        assert_eq!(open_plan_for(PanelKind::Point).effects, None);

        let hud = PanelEffect::HudWindow.config();
        assert_eq!(
            hud.effects,
            vec![WindowEffect::LiquidGlassRegular, WindowEffect::HudWindow]
        );
        assert_eq!(hud.state, Some(WindowEffectState::Active));
        assert!(hud.radius.is_none() && hud.color.is_none());
        assert!(!hud.interactive);
        assert_eq!(
            PanelEffect::UnderWindowBackground.material(),
            WindowEffect::UnderWindowBackground
        );
        assert_eq!(
            PanelEffect::WindowBackground.material(),
            WindowEffect::WindowBackground
        );
    }

    #[test]
    fn visual_effect_view_capability_is_truthful_per_platform_and_kind() {
        for kind in [PanelKind::Hud, PanelKind::Output, PanelKind::TaskBoard] {
            assert!(visual_effect_view_on("macos", kind));
            assert!(!visual_effect_view_on("linux", kind));
            assert!(!visual_effect_view_on("windows", kind));
        }
        for kind in [PanelKind::Draw, PanelKind::Point] {
            assert!(!visual_effect_view_on("macos", kind));
            assert!(!visual_effect_view_on("linux", kind));
            assert!(!visual_effect_view_on("windows", kind));
        }
        for kind in PanelKind::ALL {
            assert_eq!(
                capabilities_for(kind).visual_effect_view,
                visual_effect_view_on(std::env::consts::OS, kind)
            );
            assert_eq!(
                capabilities_for(kind).multi_display,
                desktop_window_support()
            );
        }
    }

    #[test]
    fn select_monitor_defaults_to_primary_and_rejects_out_of_range_indices() {
        let monitors = two_monitors();
        let primary = select_monitor(&monitors, None)
            .expect("select primary")
            .expect("primary monitor");
        assert_eq!(primary.index, 0);
        assert!(primary.primary);
        let second = select_monitor(&monitors, Some(1))
            .expect("select second")
            .expect("second monitor");
        assert_eq!(second.index, 1);

        let error = select_monitor(&monitors, Some(2)).expect_err("out of range");
        assert_eq!(
            error,
            MonitorError::OutOfRange {
                requested: 2,
                available: 2
            }
        );
        let message = error.to_string();
        assert!(message.contains("invalid monitor index 2"));
        assert!(message.contains("2 monitor(s) available"));

        assert!(select_monitor(&[], None).expect("empty default").is_none());
        assert_eq!(
            select_monitor(&[], Some(0)).expect_err("empty explicit"),
            MonitorError::OutOfRange {
                requested: 0,
                available: 0
            }
        );
    }

    #[test]
    fn select_monitor_prefers_flagged_primary_over_first_entry() {
        let monitors = vec![
            monitor(0, 0, 0, 100, 100, 1.0, false),
            monitor(1, 100, 0, 200, 200, 1.0, true),
        ];
        let selected = select_monitor(&monitors, None)
            .expect("select primary")
            .expect("monitor");
        assert_eq!(selected.index, 1);

        let placement = placement_for(&open_plan_for(PanelKind::Draw), &monitors, None)
            .expect("fill primary-flagged monitor");
        assert_eq!(placement.monitor_index, Some(1));
        assert_eq!(placement.x, Some(100.0));
        assert_eq!(placement.y, Some(0.0));
        assert_eq!((placement.width, placement.height), (200.0, 200.0));
    }

    #[test]
    fn draw_and_point_fill_selected_monitor_in_logical_coordinates() {
        let monitors = two_monitors();
        for kind in [PanelKind::Draw, PanelKind::Point] {
            let plan = open_plan_for(kind);
            let primary = placement_for(&plan, &monitors, None).expect("primary placement");
            assert_eq!(primary.monitor_index, Some(0));
            assert_eq!((primary.x, primary.y), (Some(0.0), Some(0.0)));
            assert_eq!((primary.width, primary.height), (1280.0, 800.0));
            assert!(primary.fill_monitor && !primary.center);

            let second = placement_for(&plan, &monitors, Some(1)).expect("second placement");
            assert_eq!(second.monitor_index, Some(1));
            assert_eq!((second.x, second.y), (Some(1280.0), Some(0.0)));
            assert_eq!((second.width, second.height), (1920.0, 1080.0));
            assert!(second.fill_monitor && !second.center);
        }
    }

    #[test]
    fn fill_placement_without_monitors_falls_back_to_plan_size() {
        let plan = open_plan_for(PanelKind::Draw);
        let placement = placement_for(&plan, &[], None).expect("fallback placement");
        assert_eq!(placement.monitor_index, None);
        assert_eq!((placement.x, placement.y), (None, None));
        assert_eq!(
            (placement.width, placement.height),
            (plan.width, plan.height)
        );
        assert!(!placement.fill_monitor && !placement.center);
    }

    #[test]
    fn invalid_monitor_index_is_rejected_for_every_panel_kind() {
        let monitors = two_monitors();
        for kind in PanelKind::ALL {
            let plan = open_plan_for(kind);
            let error = placement_for(&plan, &monitors, Some(2)).expect_err("invalid index");
            assert_eq!(
                error,
                MonitorError::OutOfRange {
                    requested: 2,
                    available: 2
                }
            );
        }
    }

    #[test]
    fn floating_panels_keep_default_centering_and_center_on_explicit_monitor() {
        let monitors = two_monitors();
        let hud = open_plan_for(PanelKind::Hud);
        let default = placement_for(&hud, &monitors, None).expect("default hud placement");
        assert_eq!(default.monitor_index, None);
        assert_eq!((default.x, default.y), (None, None));
        assert_eq!((default.width, default.height), (600.0, 136.0));
        assert!(default.center && !default.fill_monitor);

        let second = placement_for(&hud, &monitors, Some(1)).expect("hud on second monitor");
        assert_eq!(second.monitor_index, Some(1));
        assert_eq!(second.x, Some(1280.0 + (1920.0 - 600.0) / 2.0));
        assert_eq!(second.y, Some((1080.0 - 136.0) / 2.0));
        assert!(!second.center && !second.fill_monitor);

        for kind in [PanelKind::Output, PanelKind::TaskBoard] {
            let plan = open_plan_for(kind);
            let centered = placement_for(&plan, &monitors, Some(0)).expect("explicit primary");
            assert_eq!(centered.monitor_index, Some(0));
            assert_eq!(centered.x, Some((1280.0 - plan.width) / 2.0));
            assert_eq!(centered.y, Some((800.0 - plan.height) / 2.0));
            assert!(!centered.center && !centered.fill_monitor);
        }
    }

    #[test]
    fn default_placement_matches_legacy_primary_monitor_behavior() {
        let monitors = two_monitors();
        for kind in PanelKind::ALL {
            let plan = open_plan_for(kind);
            let placement = placement_for(&plan, &monitors, None).expect("default placement");
            if plan.fill_primary_monitor {
                assert_eq!(placement.monitor_index, Some(0));
                assert_eq!((placement.x, placement.y), (Some(0.0), Some(0.0)));
                assert_eq!((placement.width, placement.height), (1280.0, 800.0));
            } else {
                assert_eq!(placement.monitor_index, None);
                assert_eq!((placement.x, placement.y), (None, None));
                assert_eq!(
                    (placement.width, placement.height),
                    (plan.width, plan.height)
                );
                assert_eq!(placement.center, plan.center);
            }
        }
    }

    #[test]
    fn negative_monitor_positions_and_missing_scale_are_normalized() {
        let left = monitor(0, -1920, -400, 2560, 1600, 2.0, false);
        let rect = left.logical_rect();
        assert_eq!(rect.x, -960.0);
        assert_eq!(rect.y, -200.0);
        assert_eq!((rect.width, rect.height), (1280.0, 800.0));

        for bad in [0.0, -2.0, f64::NAN, f64::INFINITY] {
            let geometry = MonitorGeometry {
                scale_factor: bad,
                ..left.clone()
            };
            let rect = geometry.logical_rect();
            assert_eq!((rect.width, rect.height), (2560.0, 1600.0));
            assert_eq!(geometry.to_dto().scale_factor, 1.0);
        }
    }

    #[test]
    fn monitor_names_are_sanitized_and_dtos_serialize_camel_case() {
        assert_eq!(sanitize_monitor_name(None), None);
        assert_eq!(sanitize_monitor_name(Some(" \t\u{0007} ")), None);
        assert_eq!(
            sanitize_monitor_name(Some("  Built-in\nRetina\tDisplay  ")),
            Some("Built-inRetinaDisplay".to_string())
        );
        let long = "x".repeat(300);
        assert_eq!(
            sanitize_monitor_name(Some(&long)).map(|s| s.len()),
            Some(128)
        );

        let geometry = MonitorGeometry {
            index: 1,
            name: sanitize_monitor_name(Some(" Side\u{0007} Display ")),
            width: 3840,
            height: 2160,
            position_x: 2560,
            position_y: -120,
            scale_factor: 2.0,
            primary: false,
        };
        let dto = geometry.to_dto();
        assert_eq!(dto.name.as_deref(), Some("Side Display"));
        let value = serde_json::to_value(&dto).expect("monitor json");
        assert_eq!(value["index"], 1);
        assert_eq!(value["name"], "Side Display");
        assert_eq!(value["width"], 3840);
        assert_eq!(value["height"], 2160);
        assert_eq!(value["scaleFactor"], 2.0);
        assert_eq!(value["position"]["x"], 2560);
        assert_eq!(value["position"]["y"], -120);
        assert_eq!(value["primary"], false);
    }
}
