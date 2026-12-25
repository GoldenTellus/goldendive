// Esc matrix (ADR-0001 §行为不变量 6 / scope H-03). Pure state + transitions.

export type EscContext = "global" | "hud" | "confirm" | "textInput" | "dialog";

export type EscAction =
  | "none"
  | "stopSpeechClearInk"
  | "killAll"
  | "denyConfirm"
  | "fieldOwned"
  | "hudStopListening"
  | "hudStopRun"
  | "hudClose";

export const DOUBLE_ESC_WINDOW_MS = 1000;

export interface EscState {
  lastUserEscAtMs: number | null;
}

export interface EscRuntime {
  listening: boolean;
  listeningPaused: boolean;
  speechActive: boolean;
  inkCount: number;
  runActive: boolean;
  approvalPending: boolean;
  captureActive: boolean;
  hudOpen: boolean;
  label: string;
}

export interface EscResult {
  state: EscState;
  action: EscAction;
  /** Whether the key should be prevented from reaching a normal target. */
  swallow: boolean;
  killAll: boolean;
  runtime: EscRuntime;
}

export function createEscState(): EscState {
  return { lastUserEscAtMs: null };
}

export function createEscRuntime(overrides: Partial<EscRuntime> = {}): EscRuntime {
  return {
    listening: false,
    listeningPaused: false,
    speechActive: false,
    inkCount: 0,
    runActive: false,
    approvalPending: false,
    captureActive: false,
    hudOpen: false,
    label: "idle",
    ...overrides,
  };
}

export interface EscPressOptions {
  /** Injected events are ignored: only user Esc counts. */
  trusted?: boolean;
}

export function pressEsc(
  state: EscState,
  context: EscContext,
  runtime: EscRuntime,
  nowMs: number,
  options: EscPressOptions = {},
): EscResult {
  const trusted = options.trusted ?? true;
  if (!trusted) {
    return { state, action: "none", swallow: false, killAll: false, runtime };
  }

  if (context === "textInput" || context === "dialog") {
    // The focused field/dialog owns the key; never trigger the global matrix.
    return { state: { lastUserEscAtMs: null }, action: "fieldOwned", swallow: false, killAll: false, runtime };
  }

  if (context === "confirm") {
    return {
      state: { lastUserEscAtMs: null },
      action: "denyConfirm",
      swallow: true,
      killAll: false,
      runtime,
    };
  }

  const isDouble =
    state.lastUserEscAtMs !== null &&
    nowMs >= state.lastUserEscAtMs &&
    nowMs - state.lastUserEscAtMs <= DOUBLE_ESC_WINDOW_MS;

  if (isDouble) {
    return {
      state: { lastUserEscAtMs: null },
      action: "killAll",
      swallow: false,
      killAll: true,
      runtime: {
        ...runtime,
        speechActive: false,
        inkCount: 0,
        listening: false,
        listeningPaused: true,
        runActive: false,
        approvalPending: false,
        captureActive: false,
        label: "paused",
      },
    };
  }

  const nextState: EscState = { lastUserEscAtMs: nowMs };

  if (context === "hud") {
    if (runtime.listening) {
      return {
        state: nextState,
        action: "hudStopListening",
        swallow: false,
        killAll: false,
        runtime: { ...runtime, listening: false },
      };
    }
    if (runtime.runActive) {
      return {
        state: nextState,
        action: "hudStopRun",
        swallow: false,
        killAll: false,
        runtime: { ...runtime, runActive: false },
      };
    }
    if (runtime.hudOpen) {
      return {
        state: nextState,
        action: "hudClose",
        swallow: false,
        killAll: false,
        runtime: { ...runtime, hudOpen: false },
      };
    }
    return { state: nextState, action: "none", swallow: false, killAll: false, runtime };
  }

  // Single user Esc: stop speech + clear ink. Do not swallow normal Esc; do not stop listening/task.
  return {
    state: nextState,
    action: "stopSpeechClearInk",
    swallow: false,
    killAll: false,
    runtime: { ...runtime, speechActive: false, inkCount: 0 },
  };
}

export const KILL_ALL_EFFECTS = [
  "stop task",
  "stop approvals",
  "stop capture",
  "label -> paused",
  "live voice -> listeningPaused",
  "stop speech",
  "clear ink",
] as const;

export const HUD_ESC_ORDER = ["stop listening", "stop run", "close HUD"] as const;
