// Point overlay state (ADR-0001 §行为不变量 16, scope D-05 / H-02).

import { PanelSpec, specFor } from "./panels";

export const POINT_DEFAULT_ENABLED = false;
export const POINT_MARK_FADE_MS = 3000;
export const POINT_RING_DEFAULT_SECONDS = 6;
export const POINT_RING_MIN_SECONDS = 2;
export const POINT_RING_MAX_SECONDS = 30;
export const POINT_BATCH_MAX_MS = 10 * 60 * 1000;

export interface PointMark {
  id: string;
  label: string;
  createdAtMs: number;
  expiresAtMs: number;
}

export interface PointState {
  enabled: boolean;
  pointerContext: boolean;
  ringSeconds: number;
  marks: PointMark[];
}

export interface PointInit {
  enabled?: boolean;
  pointerContext?: boolean;
  ringSeconds?: number;
}

export function clampRingSeconds(seconds: number): number {
  if (!Number.isFinite(seconds)) return POINT_RING_DEFAULT_SECONDS;
  return Math.min(POINT_RING_MAX_SECONDS, Math.max(POINT_RING_MIN_SECONDS, Math.round(seconds)));
}

export function createPointState(init: PointInit = {}): PointState {
  return {
    enabled: init.enabled ?? POINT_DEFAULT_ENABLED,
    pointerContext: init.pointerContext ?? true,
    ringSeconds: clampRingSeconds(init.ringSeconds ?? POINT_RING_DEFAULT_SECONDS),
    marks: [],
  };
}

/** Point overlay is only enabled on explicit user request; marks fade 3s after placement. */
export function addPointMark(state: PointState, id: string, label: string, nowMs: number): PointState {
  if (!state.enabled) return state;
  return {
    ...state,
    marks: [...state.marks, { id, label, createdAtMs: nowMs, expiresAtMs: nowMs + POINT_MARK_FADE_MS }],
  };
}

export function tickPointMarks(state: PointState, nowMs: number): PointState {
  const marks = state.marks.filter((mark) => nowMs < mark.expiresAtMs);
  return marks.length === state.marks.length ? state : { ...state, marks };
}

export function clearPointMarks(state: PointState): PointState {
  return { ...state, marks: [] };
}

export function markFadeRemainingMs(mark: PointMark, nowMs: number): number {
  return Math.max(0, mark.expiresAtMs - nowMs);
}

export function pointOverlaySpec(): PanelSpec {
  return specFor("point");
}

export interface PointInvariants {
  level: "screenSaver";
  nonactivating: boolean;
  clickThrough: boolean;
  canBecomeKey: boolean;
  sharing: "none" | "readOnly";
  markFadeMs: number;
  batchMaxMs: number;
  skipOwnIgnoreMouseWindows: boolean;
}

export function pointInvariants(): PointInvariants {
  const spec = pointOverlaySpec();
  return {
    level: "screenSaver",
    nonactivating: true,
    clickThrough: spec.clickThrough,
    canBecomeKey: false,
    sharing: spec.sharing,
    markFadeMs: POINT_MARK_FADE_MS,
    batchMaxMs: POINT_BATCH_MAX_MS,
    skipOwnIgnoreMouseWindows: true,
  };
}
