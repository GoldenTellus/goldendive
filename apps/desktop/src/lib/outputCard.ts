// Output card timeout/hover/held/pinned rules (ADR-0001 §行为不变量 15 / scope H-02).

export const OUTPUT_CARD_DEFAULT_SECONDS = 20;
export const OUTPUT_CARD_MIN_SECONDS = 2;
export const OUTPUT_CARD_MAX_SECONDS = 60;

export type OutputPersistentReason = "signIn" | "allow" | "transcript" | "key" | "queued" | null;

export const OUTPUT_PERSISTENT_REASONS: readonly Exclude<OutputPersistentReason, null>[] = [
  "signIn",
  "allow",
  "transcript",
  "key",
  "queued",
];

export interface OutputCardState {
  totalMs: number;
  remainingMs: number;
  hovered: boolean;
  held: boolean;
  pinned: boolean;
  persistent: OutputPersistentReason;
  visible: boolean;
  dismissed: boolean;
}

export function clampOutputCardSeconds(seconds: number): number {
  if (!Number.isFinite(seconds)) return OUTPUT_CARD_DEFAULT_SECONDS;
  return Math.min(OUTPUT_CARD_MAX_SECONDS, Math.max(OUTPUT_CARD_MIN_SECONDS, Math.round(seconds)));
}

export interface OutputCardInit {
  seconds?: number;
  held?: boolean;
  pinned?: boolean;
  persistent?: OutputPersistentReason;
}

export function createOutputCard(init: OutputCardInit = {}): OutputCardState {
  const totalMs = clampOutputCardSeconds(init.seconds ?? OUTPUT_CARD_DEFAULT_SECONDS) * 1000;
  return {
    totalMs,
    remainingMs: totalMs,
    hovered: false,
    held: init.held ?? false,
    pinned: init.pinned ?? false,
    persistent: init.persistent ?? null,
    visible: true,
    dismissed: false,
  };
}

/** Hover pauses; leaving resets the countdown from the full duration. */
export function setOutputHover(state: OutputCardState, hovered: boolean): OutputCardState {
  if (hovered) return { ...state, hovered: true };
  if (!state.hovered) return state;
  return { ...state, hovered: false, remainingMs: state.totalMs };
}

export function setOutputHeld(state: OutputCardState, held: boolean): OutputCardState {
  return { ...state, held };
}

export function setOutputPinned(state: OutputCardState, pinned: boolean): OutputCardState {
  return { ...state, pinned };
}

export function setOutputPersistent(state: OutputCardState, persistent: OutputPersistentReason): OutputCardState {
  return { ...state, persistent };
}

export function isOutputPersistent(state: OutputCardState): boolean {
  return state.hovered || state.held || state.pinned || state.persistent !== null;
}

export function tickOutputCard(state: OutputCardState, elapsedMs: number): OutputCardState {
  if (!state.visible || state.dismissed) return state;
  if (isOutputPersistent(state)) return state;
  const delta = Math.max(0, elapsedMs);
  const remainingMs = Math.max(0, state.remainingMs - delta);
  if (remainingMs === 0) {
    return { ...state, remainingMs: 0, visible: false, dismissed: true };
  }
  return { ...state, remainingMs };
}

export function resetOutputCard(state: OutputCardState): OutputCardState {
  return {
    ...state,
    remainingMs: state.totalMs,
    visible: true,
    dismissed: false,
  };
}

export function outputCardSeconds(state: OutputCardState): number {
  return Math.ceil(state.remainingMs / 1000);
}
