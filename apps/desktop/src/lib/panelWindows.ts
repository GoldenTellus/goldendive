// Secondary panel window model mirrored from apps/desktop/src-tauri/src/panel_windows.rs.
// These windows are created only by Tauri commands in the desktop runtime; the web
// preview uses an explicit unavailable/mock snapshot and never claims OS windows.

import { PANEL_SPECS, type KeyPolicy, type PanelLevel, type SharingMode, type WindowKind } from "./panels";

export const PANEL_IDS = ["hud", "draw", "point", "taskboard", "output"] as const;
export type PanelId = (typeof PANEL_IDS)[number];

export const PANEL_STATE_EVENT = "panel://state";

export const PANEL_SPEC_KIND: Record<PanelId, WindowKind> = {
  hud: "hud",
  draw: "draw",
  point: "point",
  taskboard: "dashboard",
  output: "output",
};

export const PANEL_TITLES: Record<PanelId, string> = {
  hud: "HUD command bar",
  draw: "Draw / overlay",
  point: "Point overlay",
  taskboard: "Task board",
  output: "Output card",
};

export const PANEL_WINDOW_LABELS: Record<PanelId, string> = {
  hud: "panel-hud",
  draw: "panel-draw",
  point: "panel-point",
  taskboard: "panel-taskboard",
  output: "panel-output",
};

export const PANEL_ROUTES: Record<PanelId, string> = {
  hud: "?panel=hud",
  draw: "?panel=draw",
  point: "?panel=point",
  taskboard: "?panel=taskboard",
  output: "?panel=output",
};

export const PANEL_SNAPSHOT_DETAIL =
  "Real Tauri secondary WebView windows created via WebviewWindowBuilder with safe defaults from gd-desktop::spec_for. State is tracked by the shell; no CGWindowList runtime probe is run.";

export const MOCK_PANEL_DETAIL =
  "Web preview mock: Tauri window commands are unavailable; no native window is created or claimed.";

export const PANEL_LIMITATION_NSPANEL =
  "NSPanel nonactivating style mask is not exposed by Tauri 2; a regular borderless NSWindow is used (focus best-effort).";
export const PANEL_LIMITATION_SHARING =
  "sharingType is set via Tauri content_protected (true -> .none, false -> .readOnly); no runtime CGWindowList probe is run.";
export const PANEL_LIMITATION_VIBRANCY =
  "NSVisualEffectView vibrancy is not wired; the window is transparent WebView content only.";
export const PANEL_LIMITATION_EVENT_TAP = "CGEventTap and other global input hooks are not wired.";
export const PANEL_LIMITATION_COLLECTION =
  "visible_on_all_workspaces maps to NSWindowCollectionBehaviorCanJoinAllSpaces only; fullScreenAuxiliary/stationary/ignoresCycle are not exposed by Tauri 2.";

export const PANEL_SNAPSHOT_LIMITATIONS: readonly string[] = [
  PANEL_LIMITATION_NSPANEL,
  PANEL_LIMITATION_SHARING,
  PANEL_LIMITATION_VIBRANCY,
  PANEL_LIMITATION_EVENT_TAP,
  PANEL_LIMITATION_COLLECTION,
];

export interface PanelCapabilities {
  alwaysOnTop: boolean;
  transparent: boolean;
  decorationsOff: boolean;
  skipTaskbar: boolean;
  visibleOnAllWorkspaces: boolean;
  focusable: boolean;
  clickThrough: boolean;
  sharingTypeViaContentProtected: boolean;
  levelExact: boolean;
  nonactivatingPanel: boolean;
  screenSaverLevel: boolean;
  visualEffectView: boolean;
  eventTap: boolean;
}

export interface PanelEntry {
  kind: PanelId;
  title: string;
  windowLabel: string;
  route: string;
  specKind: WindowKind;
  level: PanelLevel;
  nonactivating: boolean;
  sharing: SharingMode;
  keyPolicy: KeyPolicy;
  clickThrough: boolean;
  defaultClickThrough: boolean;
  contentProtected: boolean;
  open: boolean;
  visible: boolean;
  capabilities: PanelCapabilities;
  limitations: string[];
}

export interface PanelPoint {
  x: number;
  y: number;
}

export interface PanelMonitor {
  index: number;
  name: string | null;
  width: number;
  height: number;
  scaleFactor: number;
  position: PanelPoint;
  primary: boolean;
}

export function panelMonitorLabel(monitor: PanelMonitor): string {
  const base = monitor.name?.trim() || `Display ${monitor.index + 1}`;
  const primary = monitor.primary ? " (primary)" : "";
  return `${base}${primary} · ${monitor.width}×${monitor.height} @${monitor.scaleFactor.toFixed(2)}x`;
}

export interface PanelSnapshot {
  panels: PanelEntry[];
  openCount: number;
  visibleCount: number;
  simulated: boolean;
  liveProbe: boolean;
  supported: boolean;
  platform: string;
  event: string;
  detail: string;
  limitations: string[];
}

export function isPanelId(value: unknown): value is PanelId {
  return typeof value === "string" && (PANEL_IDS as readonly string[]).includes(value);
}

export function panelSpecFor(kind: PanelId) {
  return PANEL_SPECS[PANEL_SPEC_KIND[kind]];
}

export function panelRouteFor(kind: PanelId): string {
  return `?panel=${kind}`;
}

/** Parse `?panel=...` from a search string and/or hash (`#panel=...`, `#/?panel=...`). */
export function parsePanelRoute(search: string, hash: string): PanelId | null {
  for (const raw of [search, hash]) {
    const value = raw.replace(/^#/, "");
    if (!value) continue;
    const query = value.includes("?") ? value.slice(value.indexOf("?") + 1) : value;
    const panel = new URLSearchParams(query).get("panel");
    if (isPanelId(panel)) return panel;
  }
  return null;
}

export function currentPanelRoute(): PanelId | null {
  if (typeof window === "undefined" || typeof window.location === "undefined") return null;
  return parsePanelRoute(window.location.search, window.location.hash);
}

export function panelCapabilitiesFor(kind: PanelId): PanelCapabilities {
  const spec = panelSpecFor(kind);
  const alwaysOnTop = spec.level !== "normal";
  const focusable = spec.keyPolicy !== "never";
  const levelExact =
    (spec.level === "floating" && alwaysOnTop) || (spec.level === "normal" && !alwaysOnTop);
  return {
    alwaysOnTop,
    transparent: true,
    decorationsOff: true,
    skipTaskbar: true,
    visibleOnAllWorkspaces: true,
    focusable,
    clickThrough: true,
    sharingTypeViaContentProtected: true,
    levelExact,
    nonactivatingPanel: false,
    screenSaverLevel: false,
    visualEffectView: false,
    eventTap: false,
  };
}

export function panelLimitationsFor(kind: PanelId): string[] {
  const spec = panelSpecFor(kind);
  const caps = panelCapabilitiesFor(kind);
  const out = [
    PANEL_LIMITATION_NSPANEL,
    PANEL_LIMITATION_SHARING,
    PANEL_LIMITATION_VIBRANCY,
    PANEL_LIMITATION_EVENT_TAP,
    PANEL_LIMITATION_COLLECTION,
  ];
  if (!caps.levelExact) {
    if (spec.level === "screenSaver") {
      out.push(
        "Requested level screenSaver is not exposed by Tauri 2; always_on_top maps to NSFloatingWindowLevel (floating) only.",
      );
    } else if (spec.level === "screenSaverMinusOne") {
      out.push(
        "Requested level screenSaverMinusOne is not exposed by Tauri 2; always_on_top maps to NSFloatingWindowLevel (floating) only.",
      );
    } else {
      out.push(
        "Requested level is not exposed by Tauri 2; always_on_top maps to NSFloatingWindowLevel (floating) only.",
      );
    }
  }
  if (spec.keyPolicy === "never") {
    out.push(
      "focusable=false disables canBecomeKeyWindow (key policy never); NSPanel nonactivating is still not available.",
    );
  }
  if (kind === "draw") {
    out.push(
      "Draw maps to WindowKind::Draw (overlay window kind stays spec-only); per-display full-screen geometry spans only the primary monitor.",
    );
  }
  if (kind === "point") {
    out.push("Point is off by default; this window opens only after an explicit user request (no auto-open).");
  }
  if (kind === "taskboard") {
    out.push(
      "Task board maps to WindowKind::Dashboard (normal, key/main) because gd-desktop has no TaskBoard kind.",
    );
  }
  return out;
}

export interface PanelPresence {
  open: boolean;
  visible: boolean;
  clickThrough?: boolean;
}

export function panelEntryFor(
  kind: PanelId,
  presence: PanelPresence = { open: false, visible: false },
): PanelEntry {
  const spec = panelSpecFor(kind);
  const clickThrough =
    presence.open && presence.clickThrough !== undefined ? presence.clickThrough : spec.clickThrough;
  return {
    kind,
    title: PANEL_TITLES[kind],
    windowLabel: PANEL_WINDOW_LABELS[kind],
    route: PANEL_ROUTES[kind],
    specKind: PANEL_SPEC_KIND[kind],
    level: spec.level,
    nonactivating: spec.nonactivating,
    sharing: spec.sharing,
    keyPolicy: spec.keyPolicy,
    clickThrough,
    defaultClickThrough: spec.clickThrough,
    contentProtected: spec.sharing === "none",
    open: presence.open,
    visible: presence.open && presence.visible,
    capabilities: panelCapabilitiesFor(kind),
    limitations: panelLimitationsFor(kind),
  };
}

export interface PanelSnapshotOptions {
  simulated?: boolean;
  supported?: boolean;
  platform?: string;
  detail?: string;
  open?: Partial<Record<PanelId, { visible: boolean; clickThrough?: boolean }>>;
}

export function createPanelSnapshot(options: PanelSnapshotOptions = {}): PanelSnapshot {
  const simulated = options.simulated ?? false;
  const supported = options.supported ?? true;
  const platform = options.platform ?? (supported ? "macos" : "unavailable");
  const panels = PANEL_IDS.map((kind) => {
    const state = options.open?.[kind];
    return state
      ? panelEntryFor(kind, { open: true, visible: state.visible, clickThrough: state.clickThrough })
      : panelEntryFor(kind, { open: false, visible: false });
  });
  const detail =
    options.detail ??
    (simulated || !supported ? MOCK_PANEL_DETAIL : PANEL_SNAPSHOT_DETAIL);
  return {
    panels,
    openCount: panels.filter((panel) => panel.open).length,
    visibleCount: panels.filter((panel) => panel.visible).length,
    simulated,
    liveProbe: false,
    supported,
    platform,
    event: PANEL_STATE_EVENT,
    detail,
    limitations: [...PANEL_SNAPSHOT_LIMITATIONS],
  };
}

export function createMockPanelSnapshot(): PanelSnapshot {
  return createPanelSnapshot({
    simulated: true,
    supported: false,
    platform: "web",
    detail: MOCK_PANEL_DETAIL,
  });
}

export function createUnavailablePanelSnapshot(message: string): PanelSnapshot {
  return createPanelSnapshot({
    simulated: false,
    supported: false,
    platform: "unavailable",
    detail: `Tauri panel window commands failed: ${message}. No native window state is claimed.`,
  });
}
