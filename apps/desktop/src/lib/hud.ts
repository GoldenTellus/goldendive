// HUD state and controls (mirrors crates/gd-desktop/src/hud.rs, ADR-0001 §行为不变量 14).

export type HudPhase = "idle" | "running" | "queued" | "finished" | "failed";
export type HudInputMode = "fresh" | "steer" | "continueLast";

export const HUD_PHASES: readonly HudPhase[] = ["idle", "running", "queued", "finished", "failed"];
export const HUD_INPUT_MODES: readonly HudInputMode[] = ["fresh", "steer", "continueLast"];

export const HUD_SCALE_MIN = 70;
export const HUD_SCALE_MAX = 160;
export const HUD_SCALE_STEP = 10;
export const HUD_SCALE_DEFAULT = 100;
export const HUD_DRAG_THRESHOLD_PT = 3;

export const HUD_SHORTCUTS = [
  { keys: "⌘N", action: "New task" },
  { keys: "⌘=", action: "Zoom in +10%" },
  { keys: "⌘+", action: "Zoom in +10%" },
  { keys: "⌘−", action: "Zoom out −10%" },
  { keys: "⌘0", action: "Reset scale to 100%" },
] as const;

export interface HudState {
  visible: boolean;
  phase: HudPhase;
  listening: boolean;
  listeningPaused: boolean;
  inputMode: HudInputMode;
  scalePercent: number;
  /** Key is taken only after a deliberate click (not hover/passthrough). */
  focusedKey: boolean;
  /** Position defaults to top-center on the pointer display, remembered and edge-clamped. */
  position: { display: "pointer" | "primary"; anchor: "topCenter" | "remembered"; x: number | null; y: number | null };
}

export function createHudState(overrides: Partial<HudState> = {}): HudState {
  return {
    visible: true,
    phase: "idle",
    listening: false,
    listeningPaused: false,
    inputMode: "fresh",
    scalePercent: HUD_SCALE_DEFAULT,
    focusedKey: false,
    position: { display: "pointer", anchor: "topCenter", x: null, y: null },
    ...overrides,
  };
}

export function canCloseOnOutsideClick(phase: HudPhase): boolean {
  return phase === "idle";
}

export function isHudPhaseActive(phase: HudPhase): boolean {
  return phase === "running" || phase === "queued";
}

/** Snap to 10% steps and clamp to 70–160%. */
export function clampHudScale(percent: number): number {
  if (!Number.isFinite(percent)) return HUD_SCALE_DEFAULT;
  const clamped = Math.min(HUD_SCALE_MAX, Math.max(HUD_SCALE_MIN, percent));
  const snapped = HUD_SCALE_MIN + Math.round((clamped - HUD_SCALE_MIN) / HUD_SCALE_STEP) * HUD_SCALE_STEP;
  return Math.min(HUD_SCALE_MAX, Math.max(HUD_SCALE_MIN, snapped));
}

export function setHudScale(state: HudState, percent: number): HudState {
  return { ...state, scalePercent: clampHudScale(percent) };
}

export interface HudShortcutResult {
  state: HudState;
  action: "none" | "newTask" | "zoomIn" | "zoomOut" | "zoomReset";
}

export function applyHudShortcut(state: HudState, key: string, metaKey: boolean): HudShortcutResult {
  if (!metaKey) return { state, action: "none" };
  if (key === "n" || key === "N") return { state, action: "newTask" };
  if (key === "=" || key === "+") {
    return { state: setHudScale(state, state.scalePercent + HUD_SCALE_STEP), action: "zoomIn" };
  }
  if (key === "-" || key === "_") {
    return { state: setHudScale(state, state.scalePercent - HUD_SCALE_STEP), action: "zoomOut" };
  }
  if (key === "0") {
    return { state: { ...state, scalePercent: HUD_SCALE_DEFAULT }, action: "zoomReset" };
  }
  return { state, action: "none" };
}

/** Drags shorter than 3pt are treated as clicks. */
export function isDragBeyondThreshold(dxPt: number, dyPt: number): boolean {
  return Math.hypot(dxPt, dyPt) >= HUD_DRAG_THRESHOLD_PT;
}

/** Click takes key; hover does not. */
export function focusHudOnClick(state: HudState): HudState {
  return { ...state, focusedKey: true };
}

export function blurHud(state: HudState): HudState {
  return { ...state, focusedKey: false };
}

/** Clicking outside closes the HUD only in the idle phase. */
export function outsideClickHud(state: HudState): HudState {
  if (!state.visible) return state;
  if (!canCloseOnOutsideClick(state.phase)) return state;
  return { ...state, visible: false, focusedKey: false };
}

export function reopenHud(state: HudState): HudState {
  return { ...state, visible: true };
}

export function setHudInputMode(state: HudState, inputMode: HudInputMode): HudState {
  return { ...state, inputMode };
}

export function setHudPhase(state: HudState, phase: HudPhase): HudState {
  return { ...state, phase };
}

export function setHudListening(state: HudState, listening: boolean): HudState {
  if (listening) return { ...state, listening: true, listeningPaused: false };
  return { ...state, listening: false };
}
