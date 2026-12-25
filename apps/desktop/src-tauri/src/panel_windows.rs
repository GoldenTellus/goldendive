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
//! Tauri 2 does not expose NSPanel nonactivating style masks, explicit
//! `NSScreenSaverWindowLevel`, `NSVisualEffectView` or `CGEventTap`; those remain
//! documented limitations (`live_probe: false`). The panel state reported here is
//! shell-tracked window state, not a CGWindowList runtime probe.
//!
//! Inputs are restricted to the five allowlisted panel ids; window labels, titles,
//! routes and sizes are static per kind. No arbitrary label/path/geometry is
//! accepted from the frontend.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use gd_desktop::{spec_for, KeyPolicy, PanelLevel, PanelSpec, SharingMode, WindowKind};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::panel_specs::{key_policy_name, kind_name, level_name, sharing_name};

pub const PANEL_STATE_EVENT: &str = "panel://state";

pub const SNAPSHOT_DETAIL: &str =
    "Real Tauri secondary WebView windows created via WebviewWindowBuilder with safe defaults from gd-desktop::spec_for. State is tracked by the shell; no CGWindowList runtime probe is run.";

pub const LIMITATION_NSPANEL: &str =
    "NSPanel nonactivating style mask is not exposed by Tauri 2; a regular borderless NSWindow is used (focus best-effort).";
pub const LIMITATION_SHARING: &str =
    "sharingType is set via Tauri content_protected (true -> .none, false -> .readOnly); no runtime CGWindowList probe is run.";
pub const LIMITATION_VIBRANCY: &str =
    "NSVisualEffectView vibrancy is not wired; the window is transparent WebView content only.";
pub const LIMITATION_EVENT_TAP: &str =
    "CGEventTap and other global input hooks are not wired.";
pub const LIMITATION_COLLECTION: &str =
    "visible_on_all_workspaces maps to NSWindowCollectionBehaviorCanJoinAllSpaces only; fullScreenAuxiliary/stationary/ignoresCycle are not exposed by Tauri 2.";
pub const SNAPSHOT_LIMITATIONS: [&str; 5] = [
    LIMITATION_NSPANEL,
    LIMITATION_SHARING,
    LIMITATION_VIBRANCY,
    LIMITATION_EVENT_TAP,
    LIMITATION_COLLECTION,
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

/// Safe window-build plan derived from the panel spec. Pure and unit-tested.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelOpenPlan {
    pub kind: PanelKind,
    pub width: f64,
    pub height: f64,
    pub fill_primary_monitor: bool,
    pub center: bool,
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
    let level_exact = matches!(
        (spec.level, always_on_top),
        (PanelLevel::Floating, true) | (PanelLevel::Normal, false)
    );
    let (width, height, fill_primary_monitor, center) = match kind {
        PanelKind::Hud => (600.0, 136.0, false, true),
        PanelKind::Draw | PanelKind::Point => (1280.0, 800.0, true, false),
        PanelKind::TaskBoard => (760.0, 440.0, false, true),
        PanelKind::Output => (560.0, 240.0, false, true),
    };
    PanelOpenPlan {
        kind,
        width,
        height,
        fill_primary_monitor,
        center,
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
    pub event_tap: bool,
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
        // Not exposed by Tauri 2 without a native plugin.
        nonactivating_panel: false,
        screen_saver_level: false,
        visual_effect_view: false,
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
            "Draw maps to WindowKind::Draw (overlay window kind stays spec-only); per-display full-screen geometry spans only the primary monitor.",
        ),
        PanelKind::Point => out.push(
            "Point is off by default; this window opens only after an explicit user request (no auto-open).",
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
    }

    pub fn reset_all(&mut self) {
        self.click_through.clear();
        self.open.clear();
        self.visible.clear();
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

fn build_panel_window(
    app: &AppHandle,
    kind: PanelKind,
    plan: &PanelOpenPlan,
) -> Result<WebviewWindow, String> {
    let url = WebviewUrl::App(kind.url_path().into());
    let mut builder = WebviewWindowBuilder::new(app, kind.window_label(), url)
        .title(kind.title())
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

    if plan.fill_primary_monitor {
        if let Some(monitor) = app.primary_monitor().ok().flatten() {
            let scale = monitor.scale_factor();
            let scale = if scale > 0.0 { scale } else { 1.0 };
            let width = (monitor.size().width as f64 / scale).max(1.0);
            let height = (monitor.size().height as f64 / scale).max(1.0);
            builder = builder.inner_size(width, height).position(0.0, 0.0);
        } else {
            builder = builder.inner_size(plan.width, plan.height);
        }
    } else {
        builder = builder.inner_size(plan.width, plan.height);
        if plan.center {
            builder = builder.center();
        }
    }

    builder.build().map_err(|error| {
        format!(
            "failed to create panel window '{}': {error}",
            kind.window_label()
        )
    })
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

fn attach_panel_events(app: &AppHandle, window: &WebviewWindow, kind: PanelKind) {
    let app = app.clone();
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            if let Some(manager) = app.try_state::<PanelManager>() {
                if let Ok(mut runtime) = manager.lock() {
                    runtime.mark_closed(kind);
                    let snapshot = snapshot_from_app(&app, &runtime);
                    drop(runtime);
                    emit_panel_state(&app, &snapshot);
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
        if let Some(window) = app.get_webview_window(kind.window_label()) {
            if let Err(error) = window.destroy() {
                log::warn!(
                    "failed to destroy panel window '{}': {error}",
                    kind.window_label()
                );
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

/// Tauri command: create or show a secondary panel window from the allowlist.
#[tauri::command]
pub fn open_panel(
    app: AppHandle,
    manager: State<'_, PanelManager>,
    kind: String,
) -> Result<PanelSnapshot, String> {
    let kind = PanelKind::parse(&kind)?;
    let plan = open_plan_for(kind);
    let mut runtime = manager.lock()?;
    let click_through = runtime.click_through_for(kind);
    let main_was_focused = main_is_focused(&app);

    let (window, created) = match app.get_webview_window(kind.window_label()) {
        Some(window) => (window, false),
        None => {
            let window = build_panel_window(&app, kind, &plan)?;
            attach_panel_events(&app, &window, kind);
            (window, true)
        }
    };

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
    if let Some(window) = app.get_webview_window(kind.window_label()) {
        if let Err(error) = window.destroy() {
            return Err(format!("failed to close panel '{}': {error}", kind.id()));
        }
    }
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
        assert!(!draw.level_exact, "screenSaver-1 not exposed by Tauri");

        let point = open_plan_for(PanelKind::Point);
        assert!(point.click_through);
        assert!(point.content_protected);
        assert!(point.always_on_top);
        assert!(!point.focusable);
        assert!(!point.level_exact);

        let hud = open_plan_for(PanelKind::Hud);
        assert!(!hud.click_through);
        assert!(!hud.content_protected, "hud conservative readOnly");
        assert!(hud.always_on_top);
        assert!(hud.focusable, "whenClicked can become key best-effort");
        assert!(hud.level_exact, "floating maps to always_on_top");

        let output = open_plan_for(PanelKind::Output);
        assert!(output.click_through);
        assert!(!output.content_protected, "output conservative readOnly");
        assert!(output.always_on_top && output.focusable && output.level_exact);

        let board = open_plan_for(PanelKind::TaskBoard);
        assert!(!board.click_through);
        assert!(!board.content_protected, "dashboard readOnly");
        assert!(!board.always_on_top && board.focusable && board.level_exact);
        assert!(!board.fill_primary_monitor);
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
        assert!(!hud.visual_effect_view);
        assert!(!hud.event_tap);

        let point = capabilities_for(PanelKind::Point);
        assert!(!point.level_exact);
        assert!(!point.focusable);
        assert!(!point.nonactivating_panel && !point.screen_saver_level);
        let board = capabilities_for(PanelKind::TaskBoard);
        assert!(!board.always_on_top);
        assert!(board.level_exact);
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
        }
        let draw = limitations_for(PanelKind::Draw).join(" ");
        assert!(draw.contains("screenSaverMinusOne"));
        assert!(draw.contains("primary monitor"));
        let point = limitations_for(PanelKind::Point).join(" ");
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
        assert_eq!(snapshot.limitations.len(), 5);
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
        assert_eq!(draw["capabilities"]["levelExact"], false);
        assert_eq!(draw["capabilities"]["nonactivatingPanel"], false);
        assert_eq!(draw["capabilities"]["screenSaverLevel"], false);
        assert_eq!(draw["capabilities"]["visualEffectView"], false);
        assert_eq!(draw["capabilities"]["eventTap"], false);
        assert!(draw["limitations"]
            .as_array()
            .expect("limitations")
            .iter()
            .any(|item| item.as_str().unwrap_or("").contains("NSPanel")));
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
}
