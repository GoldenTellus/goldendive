// Desktop voice backend contract (camelCase mirrors
// apps/desktop/src-tauri/src/voice/{types.rs,error.rs,commands.rs}).
// The Tauri voice service is the authority; the web preview mock never claims
// that capture, STT or TTS works.

import type { SessionTask } from "./session";

export const VOICE_EVENT_NAME = "voice://event";
export const VOICE_EVENT_LIMIT = 64;
export const VOICE_POLL_INTERVAL_MS = 150;
export const VOICE_MAX_SPEAK_CHARS = 2_000;
export const VOICE_MAX_LANGUAGE_CHARS = 32;
export const VOICE_MAX_TTS_VOICE_CHARS = 128;
export const VOICE_EVENT_TEXT_PREVIEW_CHARS = 240;
export const VOICE_EVENT_ECHO_WINDOW_MS = 1_500;
export const VOICE_TURN_LIMIT = 16;
export const VOICE_DISPATCH_TURN_LIMIT = 4;

export const VOICE_MODES = ["continuous", "ptt"] as const;
export type VoiceMode = (typeof VOICE_MODES)[number];

export const VOICE_DISPATCH_MODES = ["dry-run", "background"] as const;
export type VoiceDispatchMode = (typeof VOICE_DISPATCH_MODES)[number];

export type VoiceBusy =
  | "idle"
  | "starting"
  | "stopping"
  | "cancelling"
  | "speaking"
  | "ptt"
  | "dispatching";
export type VoiceTone = "ok" | "warn" | "bad" | "info" | "neutral";
export type VoiceBridgeSource = "tauri" | "mock";

export interface VoiceStartRequest {
  mode?: string | null;
  language?: string | null;
  ttsVoice?: string | null;
}

export interface VoiceStatusView {
  /** idle | running | degraded | permission_denied | stopped | failed */
  state: string;
  active: boolean;
  muted: boolean;
  helperAvailable: boolean;
  helperCode: string | null;
  engineReady: boolean;
  mode: string | null;
  pendingTurns: number;
}

export interface VoiceEventView {
  kind: string;
  state: string;
  utteranceId?: number | null;
  speechUtteranceId?: string | null;
  text?: string | null;
  source?: string | null;
  audioEndId?: string | null;
  audioMs?: number | null;
  startedAtMs?: number | null;
  truncated?: boolean | null;
  cancelled?: boolean | null;
  speechFallback?: boolean | null;
  finalChunk?: boolean | null;
  sampleRateHz?: number | null;
  muted?: boolean | null;
  reason?: string | null;
  stage?: string | null;
  errorCode?: string | null;
  errorMessage?: string | null;
  attempt?: number | null;
  delayMs?: number | null;
  revalidate?: boolean | null;
  replay?: boolean | null;
  phase?: string | null;
  isFinal?: boolean | null;
  callId?: string | null;
  name?: string | null;
  atMs?: number | null;
}

export interface VoiceOutcomeView {
  status: VoiceStatusView;
  events: VoiceEventView[];
}

export interface VoiceTurnView {
  utteranceId: number;
  text: string;
  source: string;
  atMs: number;
}

export interface VoiceErrorView {
  status: number;
  code: string;
  message: string;
}

/** Mirrors apps/desktop/src-tauri/src/voice/dispatch.rs `VoiceDispatchView`. */
export interface VoiceDispatchTurnView {
  utteranceId: number;
  source: string;
  atMs: number;
  task: SessionTask | null;
  error: VoiceErrorView | null;
}

export interface VoiceDispatchView {
  mode: string;
  turns: VoiceDispatchTurnView[];
}

export function createEmptyVoiceDispatchView(mode = "dry-run"): VoiceDispatchView {
  return { mode, turns: [] };
}

export function isVoiceDispatchMode(value: string): value is VoiceDispatchMode {
  return (VOICE_DISPATCH_MODES as readonly string[]).includes(value);
}

export const MOCK_VOICE_DETAIL =
  "Web preview mock: the Tauri desktop voice backend (helper capture, cloud STT and AVSpeech TTS) is unavailable in the browser preview. Voice is not started and no session, transcript or event is fabricated.";

export const VOICE_LIMITATIONS: readonly string[] = [
  "Cloud STT only in this slice: an OpenAI-compatible BYOK provider from config.json; the API key is read from the env var named by api_key_env and never stored in the UI.",
  "Wake-word gating is not available: mode \"wake\" is rejected with 400 invalid_args.",
  "TTS uses the helper's AVSpeech voice; helper loss surfaces tts_fallback / tts_error events rather than silent success.",
  "Capture needs Microphone permission and the helper; voice never auto-starts on launch.",
  "Stopping/cancelling listening does not stop a running session task; PCM audio and tool arguments never cross the bridge.",
  "Voice dispatch defaults to dry-run; background requires explicit selection; drive is rejected (use the Session panel consent flow). Spoken text is untrusted input and still passes through SessionService/ControlPlane/SafetyGate; read-only intent detection is not wired in the desktop session layer.",
  "Spoken prose without a configured model planner returns the existing 503 planner_unavailable; no plan is invented.",
];

export const VOICE_ERROR_HINTS: Record<string, string> = {
  provider_not_configured:
    "Add an STT provider (baseUrl, model, apiKeyEnv) in config.json / Settings › BYOK Providers.",
  stt_key_missing:
    "Export the configured api_key_env variable in the environment that launches the desktop app.",
  helper_unavailable:
    "Start the helper from Settings › Helper process and grant Microphone permission.",
  voice_not_started: "Start a voice session before speaking or using push-to-talk.",
  invalid_args:
    "Check mode (continuous or ptt), language/ttsVoice bounds, speak text (1–2000 chars), dispatch mode (dry-run/background) and turn bounds.",
  permission_denied: "Grant Microphone permission to goldendive in System Settings, then retry.",
  text_too_long: `Speak text is bounded to ${VOICE_MAX_SPEAK_CHARS} characters.`,
  empty_text: "Enter text to speak.",
  no_pending_turns: "Speak a finalized utterance first; only pending voice turns can be dispatched.",
  drive_not_supported:
    "Voice dispatch supports dry-run (default) and background only; use the Session panel for explicit drive consent.",
  run_in_progress: "Another session task is active; wait for it or stop it before dispatching.",
  planner_unavailable:
    "Spoken prose needs a configured model planner; use safe line commands (e.g. click 10 20) or configure a provider.",
  turn_not_found: "That turn was already dispatched or is no longer retained; speak again.",
};

export function voiceErrorHint(code: string | null | undefined): string | null {
  if (!code) return null;
  return VOICE_ERROR_HINTS[code] ?? null;
}

export function createLoadingVoiceStatus(): VoiceStatusView {
  return {
    state: "idle",
    active: false,
    muted: false,
    helperAvailable: false,
    helperCode: "loading",
    engineReady: false,
    mode: null,
    pendingTurns: 0,
  };
}

export function createMockVoiceStatus(): VoiceStatusView {
  return {
    state: "idle",
    active: false,
    muted: false,
    helperAvailable: false,
    helperCode: "mock",
    engineReady: false,
    mode: null,
    pendingTurns: 0,
  };
}

export function voiceStatusUnavailable(
  _message: string,
  code = "ipc_error",
  _command = "voice_status",
): VoiceStatusView {
  return {
    state: "failed",
    active: false,
    muted: false,
    helperAvailable: false,
    helperCode: code,
    engineReady: false,
    mode: null,
    pendingTurns: 0,
  };
}

export function voiceOutcomeUnavailable(
  message: string,
  code = "ipc_error",
  command = "voice_start",
): VoiceOutcomeView {
  return { status: voiceStatusUnavailable(message, code, command), events: [] };
}

export function isVoiceRunning(status: VoiceStatusView): boolean {
  return status.active || status.state === "running";
}

export function voiceStateLabel(state: string): string {
  if (state === "permission_denied") return "permission denied";
  return state || "idle";
}

export function voiceStateTone(state: string): VoiceTone {
  if (state === "running") return "ok";
  if (state === "degraded") return "warn";
  if (state === "failed" || state === "permission_denied") return "bad";
  if (state === "stopped") return "neutral";
  return "info";
}

export function validateVoiceSpeakText(text: string): string | null {
  if (text.trim().length === 0) return "speak text must not be empty";
  if ([...text].length > VOICE_MAX_SPEAK_CHARS) {
    return `speak text exceeds ${VOICE_MAX_SPEAK_CHARS} characters`;
  }
  return null;
}

export function mergeVoiceTurns(
  previous: VoiceTurnView[],
  incoming: VoiceTurnView[],
  limit = VOICE_TURN_LIMIT,
): VoiceTurnView[] {
  if (incoming.length === 0) return previous;
  const seen = new Set(incoming.map((turn) => turn.utteranceId));
  const next = previous.filter((turn) => !seen.has(turn.utteranceId)).concat(incoming);
  return next.length > limit ? next.slice(next.length - limit) : next;
}
