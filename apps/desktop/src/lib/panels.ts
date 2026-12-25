// Explicit window/panel state model (mirrors crates/gd-desktop/src/windows.rs, ADR-0001).

export type WindowKind =
  | "overlay"
  | "draw"
  | "confirm"
  | "island"
  | "hud"
  | "output"
  | "point"
  | "permissionHelper"
  | "dashboard"
  | "settings";

export const WINDOW_KINDS: readonly WindowKind[] = [
  "overlay",
  "draw",
  "confirm",
  "island",
  "hud",
  "output",
  "point",
  "permissionHelper",
  "dashboard",
  "settings",
];

export type PanelLevel = "screenSaver" | "screenSaverMinusOne" | "floating" | "normal";
export type SharingMode = "none" | "readOnly";
export type KeyPolicy = "never" | "whenClicked" | "typingOrApproval" | "always";

export interface PanelSpec {
  kind: WindowKind;
  level: PanelLevel;
  nonactivating: boolean;
  clickThrough: boolean;
  keyPolicy: KeyPolicy;
  sharing: SharingMode;
}

function spec(
  kind: WindowKind,
  level: PanelLevel,
  nonactivating: boolean,
  clickThrough: boolean,
  keyPolicy: KeyPolicy,
  sharing: SharingMode,
): PanelSpec {
  return { kind, level, nonactivating, clickThrough, keyPolicy, sharing };
}

/** Mirrors gd_desktop::spec_for. HUD/Output sharing remains PoC-pending; conservative readOnly. */
export const PANEL_SPECS: Record<WindowKind, PanelSpec> = {
  overlay: spec("overlay", "screenSaver", true, true, "typingOrApproval", "none"),
  draw: spec("draw", "screenSaverMinusOne", true, true, "never", "none"),
  confirm: spec("confirm", "floating", true, false, "whenClicked", "none"),
  island: spec("island", "floating", true, false, "typingOrApproval", "none"),
  hud: spec("hud", "floating", true, false, "whenClicked", "readOnly"),
  output: spec("output", "floating", true, true, "whenClicked", "readOnly"),
  point: spec("point", "screenSaver", true, true, "never", "none"),
  permissionHelper: spec("permissionHelper", "floating", true, false, "whenClicked", "none"),
  dashboard: spec("dashboard", "normal", false, false, "always", "readOnly"),
  settings: spec("settings", "normal", false, false, "always", "readOnly"),
};

export function specFor(kind: WindowKind): PanelSpec {
  return PANEL_SPECS[kind];
}

export type CaptureMode = "none" | "screen" | "window";
export type OverlayPhase = "hidden" | "passive" | "confirmPill" | "drawing" | "pointing";

export interface OverlayState {
  phase: OverlayPhase;
  captureMode: CaptureMode;
  privateWindow: boolean;
  /** "Let the model see overlay/draw" setting: default off. */
  modelVisibleToggle: boolean;
  drawSharing: SharingMode;
  modelCanSeeDraw: boolean;
  /** ADR requires resending the window list whenever the draw sharing type changes. */
  resendWindowList: boolean;
}

/** Model visibility requires screen capture (not window capture), non-private, and explicit opt-in. */
export function modelCanSeeDraw(captureMode: CaptureMode, privateWindow: boolean, toggle: boolean): boolean {
  return toggle && captureMode === "screen" && !privateWindow;
}

export function drawSharingFor(captureMode: CaptureMode, privateWindow: boolean, toggle: boolean): SharingMode {
  return modelCanSeeDraw(captureMode, privateWindow, toggle) ? "readOnly" : "none";
}

export function createOverlayState(init: Partial<Pick<OverlayState, "phase" | "captureMode" | "privateWindow" | "modelVisibleToggle">> = {}): OverlayState {
  const phase = init.phase ?? "hidden";
  const captureMode = init.captureMode ?? "none";
  const privateWindow = init.privateWindow ?? false;
  const modelVisibleToggle = init.modelVisibleToggle ?? false;
  const visible = modelCanSeeDraw(captureMode, privateWindow, modelVisibleToggle);
  return {
    phase,
    captureMode,
    privateWindow,
    modelVisibleToggle,
    drawSharing: visible ? "readOnly" : "none",
    modelCanSeeDraw: visible,
    resendWindowList: false,
  };
}

function applyOverlayChange(state: OverlayState, patch: Partial<OverlayState>): OverlayState {
  const next = { ...state, ...patch };
  const visible = modelCanSeeDraw(next.captureMode, next.privateWindow, next.modelVisibleToggle);
  const drawSharing: SharingMode = visible ? "readOnly" : "none";
  return {
    ...next,
    modelCanSeeDraw: visible,
    drawSharing,
    resendWindowList: drawSharing !== state.drawSharing,
  };
}

export function selectCaptureMode(state: OverlayState, captureMode: CaptureMode): OverlayState {
  return applyOverlayChange(state, { captureMode });
}

/** Private windows never include the draw layer; draw sharing is forced to none. */
export function setPrivateWindow(state: OverlayState, privateWindow: boolean): OverlayState {
  return applyOverlayChange(state, { privateWindow });
}

export function setModelVisibleToggle(state: OverlayState, modelVisibleToggle: boolean): OverlayState {
  return applyOverlayChange(state, { modelVisibleToggle });
}

export function setOverlayPhase(state: OverlayState, phase: OverlayPhase): OverlayState {
  return { ...state, phase };
}

export function effectiveSharing(kind: WindowKind, overlay: OverlayState): SharingMode {
  if (kind === "draw") return overlay.drawSharing;
  return specFor(kind).sharing;
}

export interface OverlayFlags {
  level: PanelLevel;
  nonactivating: true;
  clickThrough: boolean;
  canBecomeKey: boolean;
  swallowMouse: boolean;
  sharing: SharingMode;
  hitTest: "pillOnly" | "none" | "cardOnly";
}

/** Overlay is nonactivating and click-through; only the confirm pill can become key / take clicks. */
export function overlayFlags(state: OverlayState): OverlayFlags {
  const pill = state.phase === "confirmPill";
  const base = specFor("overlay");
  return {
    level: base.level,
    nonactivating: true,
    clickThrough: !pill,
    canBecomeKey: pill,
    swallowMouse: pill,
    sharing: base.sharing,
    hitTest: pill ? "pillOnly" : state.phase === "drawing" ? "cardOnly" : "none",
  };
}

export type SharingProbeLabel =
  | "explicit-none"
  | "poc-pending-conservative-readOnly"
  | "normal-window-readOnly";

export interface SharingProbeInfo {
  sharing: SharingMode;
  label: SharingProbeLabel;
  liveProbe: false;
  note: string;
}

export function sharingProbeInfo(kind: WindowKind): SharingProbeInfo {
  const spec = specFor(kind);
  if (kind === "hud" || kind === "output") {
    return {
      sharing: spec.sharing,
      label: "poc-pending-conservative-readOnly",
      liveProbe: false,
      note: "Sharing type is PoC-pending; conservative readOnly until a runtime probe confirms.",
    };
  }
  if (kind === "dashboard" || kind === "settings") {
    return {
      sharing: spec.sharing,
      label: "normal-window-readOnly",
      liveProbe: false,
      note: "Normal key/main window; shared readOnly.",
    };
  }
  return {
    sharing: spec.sharing,
    label: "explicit-none",
    liveProbe: false,
    note: "Explicit sharingType=.none in the panel specification; runtime probe still pending.",
  };
}
