// Confirmation state machine (mirrors crates/gd-desktop/src/confirm.rs and ADR-0001 §行为不变量 5).
// Pure logic: the Rust SafetyGate remains the only authority; the UI only renders and reports intent.

export type ConfirmOutcome = "pending" | "approved" | "denied" | "timedOut" | "withdrawn";
export type ApprovalSource = "click" | "keyboard" | "voice" | "injected" | "tooEarly";

export const UI_CONFIRM_DEFAULT_SECONDS = 3;
export const UI_CONFIRM_MIN_SECONDS = 1;
export const UI_CONFIRM_MAX_SECONDS = 10;
export const API_CONFIRM_DEFAULT_SECONDS = 60;
export const TASK_APPROVAL_MIN_SECONDS = 5;
export const TASK_APPROVAL_MAX_SECONDS = 900;
export const TASK_APPROVAL_DEFAULT_SECONDS = 300;
/** Guard against accidental immediate approval; Rust re-validates all replies with its own clock. */
export const APPROVAL_MIN_ELAPSED_MS = 150;
/** Voice confirmation is not available in this shell; UI must show a hint instead of pretending. */
export const VOICE_CONFIRM_AVAILABLE = false;

export function clampUiConfirmSeconds(seconds: number): number {
  if (!Number.isFinite(seconds)) return UI_CONFIRM_DEFAULT_SECONDS;
  return Math.min(UI_CONFIRM_MAX_SECONDS, Math.max(UI_CONFIRM_MIN_SECONDS, Math.round(seconds)));
}

export function clampTaskApprovalSeconds(seconds: number): number {
  if (!Number.isFinite(seconds)) return TASK_APPROVAL_DEFAULT_SECONDS;
  return Math.min(TASK_APPROVAL_MAX_SECONDS, Math.max(TASK_APPROVAL_MIN_SECONDS, Math.round(seconds)));
}

export interface ConfirmState {
  confirmId: string;
  remainingMs: number;
  totalMs: number;
  hoverPaused: boolean;
  manualOnly: boolean;
  outcome: ConfirmOutcome;
  approvedBy: ApprovalSource | null;
  rejectionCounted: boolean;
  elapsedMs: number;
  /** API request-window expiry cannot be paused by UI hover. */
  requestWindowLocked: boolean;
}

export interface ConfirmOptions {
  confirmId?: string;
  manualOnly?: boolean;
}

export function createUiConfirm(
  seconds: number = UI_CONFIRM_DEFAULT_SECONDS,
  options: ConfirmOptions = {},
): ConfirmState {
  const totalMs = clampUiConfirmSeconds(seconds) * 1000;
  return baseConfirm(options.confirmId ?? "confirm-1", totalMs, options.manualOnly ?? false, false);
}

export function createApiConfirm(
  seconds: number = API_CONFIRM_DEFAULT_SECONDS,
  options: ConfirmOptions = {},
): ConfirmState {
  const totalMs = Number.isFinite(seconds) ? Math.max(0, Math.round(seconds * 1000)) : 0;
  return baseConfirm(options.confirmId ?? "api-confirm-1", totalMs, options.manualOnly ?? false, true);
}

function baseConfirm(
  confirmId: string,
  totalMs: number,
  manualOnly: boolean,
  requestWindowLocked: boolean,
): ConfirmState {
  return {
    confirmId,
    remainingMs: totalMs,
    totalMs,
    hoverPaused: false,
    manualOnly,
    outcome: "pending",
    approvedBy: null,
    rejectionCounted: false,
    elapsedMs: 0,
    requestWindowLocked,
  };
}

export function setConfirmHover(state: ConfirmState, hovered: boolean): ConfirmState {
  if (state.manualOnly && hovered) return state;
  if (state.requestWindowLocked && hovered) return state;
  return { ...state, hoverPaused: hovered };
}

export function tickConfirm(state: ConfirmState, elapsedMs: number): ConfirmState {
  if (state.outcome !== "pending") return state;
  const delta = Math.max(0, elapsedMs);
  if (state.hoverPaused && !state.requestWindowLocked) {
    return state;
  }
  const remainingMs = Math.max(0, state.remainingMs - delta);
  if (remainingMs === 0) {
    return {
      ...state,
      remainingMs: 0,
      elapsedMs: state.elapsedMs + delta,
      outcome: "timedOut",
      rejectionCounted: true,
    };
  }
  return { ...state, remainingMs, elapsedMs: state.elapsedMs + delta };
}

export interface ConfirmActionResult {
  state: ConfirmState;
  accepted: boolean;
  rejectedReason?: "notPending" | "injected" | "tooEarly" | "voiceUnavailable";
}

/** Only deliberate click/keyboard approval is accepted; injected events and too-early clicks are ignored. */
export function approveConfirm(
  state: ConfirmState,
  source: ApprovalSource,
  elapsedSinceRequestMs: number = state.elapsedMs,
): ConfirmActionResult {
  if (state.outcome !== "pending" || state.remainingMs <= 0) {
    return { state, accepted: false, rejectedReason: "notPending" };
  }
  if (source === "injected" || source === "tooEarly") {
    return { state, accepted: false, rejectedReason: "tooEarly" };
  }
  if (source === "voice") {
    return { state, accepted: false, rejectedReason: "voiceUnavailable" };
  }
  if (elapsedSinceRequestMs < APPROVAL_MIN_ELAPSED_MS) {
    return { state, accepted: false, rejectedReason: "tooEarly" };
  }
  return {
    state: { ...state, outcome: "approved", approvedBy: source },
    accepted: true,
  };
}

export function denyConfirm(state: ConfirmState): ConfirmState {
  if (state.outcome !== "pending") return state;
  return { ...state, outcome: "denied", rejectionCounted: true };
}

export function withdrawConfirm(state: ConfirmState): ConfirmState {
  if (state.outcome !== "pending") return state;
  return { ...state, outcome: "withdrawn" };
}

/**
 * Default cancel / Return semantics: Return and Escape deny. "Allow once" is never the
 * default action and has no Return key binding; it requires a deliberate click or key
 * activation on the button itself.
 */
export function confirmKeyboardAction(key: string): "cancel" | "none" {
  if (key === "Escape" || key === "Esc" || key === "Enter" || key === "Return") return "cancel";
  return "none";
}

export function countdownSeconds(state: ConfirmState): number {
  return Math.ceil(state.remainingMs / 1000);
}

export function voiceOverAnnouncement(state: ConfirmState): string {
  if (state.outcome === "pending") {
    const secs = countdownSeconds(state);
    return `Confirmation expires in ${secs} second${secs === 1 ? "" : "s"}. Timeout denies. Press Escape or Cancel to deny.`;
  }
  if (state.outcome === "approved") return "Confirmation approved.";
  if (state.outcome === "timedOut") return "Confirmation timed out and was denied.";
  if (state.outcome === "withdrawn") return "Confirmation was withdrawn.";
  return "Confirmation denied.";
}
