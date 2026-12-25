// Voice presentation helpers, control availability and event bounds.
// Contract types/factories live in ./voiceTypes (re-exported here).

import {
  VOICE_EVENT_ECHO_WINDOW_MS,
  VOICE_EVENT_LIMIT,
  VOICE_EVENT_TEXT_PREVIEW_CHARS,
  isVoiceRunning,
  validateVoiceSpeakText,
  voiceStateTone,
  type VoiceBusy,
  type VoiceEventView,
  type VoiceStatusView,
} from "./voiceTypes";

export * from "./voiceTypes";

export interface VoiceControlAvailability {
  preview: boolean;
  running: boolean;
  canStart: boolean;
  canStop: boolean;
  canCancel: boolean;
  canPtt: boolean;
  canSpeak: boolean;
  canEditStart: boolean;
  stateTone: ReturnType<typeof voiceStateTone>;
}

export function voiceControlAvailability(
  status: VoiceStatusView,
  source: "tauri" | "mock",
  busy: VoiceBusy,
): VoiceControlAvailability {
  const preview = source !== "tauri";
  const idle = busy === "idle";
  const running = isVoiceRunning(status);
  const engineActive =
    status.engineReady && status.state !== "idle" && status.state !== "stopped";
  const stateTone = voiceStateTone(status.state);
  return {
    preview,
    running,
    canStart: !preview && idle && !running && status.helperAvailable,
    canStop: !preview && idle && engineActive,
    canCancel: !preview && idle && engineActive,
    canPtt: !preview && (idle || busy === "ptt") && status.engineReady && status.mode === "ptt",
    canSpeak: !preview && idle && status.engineReady,
    canEditStart: !preview && idle && !running,
    stateTone,
  };
}

export interface VoiceDispatchAvailability {
  preview: boolean;
  running: boolean;
  canDispatch: boolean;
}

/** Dispatch is explicit: disabled in preview, while voice is not running, when
 * no collected turns exist, or while another voice action is busy. */
export function voiceDispatchAvailability(
  status: VoiceStatusView,
  source: "tauri" | "mock",
  busy: VoiceBusy,
  turnCount: number,
): VoiceDispatchAvailability {
  const preview = source !== "tauri";
  const running = isVoiceRunning(status);
  return {
    preview,
    running,
    canDispatch: !preview && running && busy === "idle" && turnCount > 0,
  };
}

export function appendVoiceEvents(
  previous: VoiceEventView[],
  incoming: VoiceEventView[],
  limit = VOICE_EVENT_LIMIT,
): VoiceEventView[] {
  if (incoming.length === 0) return previous;
  const next = previous.concat(incoming);
  return next.length > limit ? next.slice(next.length - limit) : next;
}

export function voiceEventFingerprint(event: VoiceEventView): string {
  return JSON.stringify(
    Object.keys(event)
      .sort()
      .map((key) => [key, event[key as keyof VoiceEventView] ?? null]),
  );
}

export interface VoiceEchoGuard {
  accept: (events: VoiceEventView[]) => VoiceEventView[];
  clear: () => void;
}

/**
 * The backend both returns events from a command outcome and emits each one on
 * `voice://event`. Suppress the duplicate within a short window while keeping
 * duplicates that arrived in the same batch.
 */
export function createVoiceEchoGuard(now: () => number = () => Date.now()): VoiceEchoGuard {
  const recent: Array<{ fp: string; at: number }> = [];
  return {
    accept(events) {
      if (events.length === 0) return [];
      const at = now();
      for (let i = recent.length - 1; i >= 0; i -= 1) {
        if (at - recent[i].at >= VOICE_EVENT_ECHO_WINDOW_MS) recent.splice(i, 1);
      }
      const accepted: VoiceEventView[] = [];
      const consumed = new Set<number>();
      for (const event of events) {
        const fp = voiceEventFingerprint(event);
        const index = recent.findIndex((entry, i) => entry.fp === fp && !consumed.has(i));
        if (index >= 0) {
          consumed.add(index);
          continue;
        }
        accepted.push(event);
      }
      for (const index of [...consumed].sort((a, b) => b - a)) recent.splice(index, 1);
      for (const event of accepted) recent.push({ fp: voiceEventFingerprint(event), at });
      if (recent.length > 512) recent.splice(0, recent.length - 512);
      return accepted;
    },
    clear() {
      recent.length = 0;
    },
  };
}

const TRANSCRIPT_KINDS = new Set([
  "transcript_partial",
  "transcript_final",
  "assistant_transcript",
  "agent_turn",
]);

export function isVoiceTranscriptEvent(event: VoiceEventView): boolean {
  return TRANSCRIPT_KINDS.has(event.kind);
}

const ERROR_KINDS = new Set([
  "error",
  "audio_error",
  "permission_denied",
  "fallback",
  "tts_error",
  "tts_fallback",
  "provider_error",
  "provider_closed",
  "reconnect_failed",
]);

export function isVoiceErrorEvent(event: VoiceEventView): boolean {
  return Boolean(event.errorCode || event.errorMessage) || ERROR_KINDS.has(event.kind);
}

function clip(text: string): string {
  const chars = [...text];
  if (chars.length <= VOICE_EVENT_TEXT_PREVIEW_CHARS) return text;
  return `${chars.slice(0, VOICE_EVENT_TEXT_PREVIEW_CHARS).join("")}…`;
}

export function voiceEventLabel(kind: string): string {
  return kind.replace(/_/g, " ");
}

export function voiceEventSummary(event: VoiceEventView): string {
  const parts: string[] = [];
  if (event.text) parts.push(`“${clip(event.text)}”`);
  if (event.errorCode) parts.push(`[${event.errorCode}]`);
  if (event.errorMessage) parts.push(clip(event.errorMessage));
  if (event.reason) parts.push(`reason=${event.reason}`);
  if (event.phase) parts.push(`phase=${event.phase}`);
  if (event.source) parts.push(`source=${event.source}`);
  if (event.utteranceId != null) parts.push(`utterance=${event.utteranceId}`);
  if (event.audioEndId) parts.push(`audioEnd=${event.audioEndId}`);
  if (event.audioMs != null) parts.push(`${event.audioMs}ms`);
  if (event.sampleRateHz != null) parts.push(`${event.sampleRateHz}Hz`);
  if (event.muted != null) parts.push(event.muted ? "muted" : "unmuted");
  if (event.truncated) parts.push("truncated");
  if (event.cancelled) parts.push("cancelled");
  if (event.speechFallback) parts.push("speech_fallback");
  if (event.isFinal != null) parts.push(event.isFinal ? "final" : "partial");
  if (event.finalChunk) parts.push("final_chunk");
  if (event.attempt != null) parts.push(`attempt=${event.attempt}`);
  if (event.delayMs != null) parts.push(`delay=${event.delayMs}ms`);
  if (event.name) parts.push(`name=${event.name}`);
  if (event.callId) parts.push(`call=${event.callId}`);
  if (event.stage) parts.push(`stage=${event.stage}`);
  return parts.join(" · ");
}

export function latestVoiceTranscripts(events: VoiceEventView[], limit = 8): VoiceEventView[] {
  return events.filter(isVoiceTranscriptEvent).slice(-limit).reverse();
}

export function latestVoiceErrors(events: VoiceEventView[], limit = 8): VoiceEventView[] {
  return events.filter(isVoiceErrorEvent).slice(-limit).reverse();
}

export interface VoicePttHold {
  readonly held: boolean;
  press: (allowed: boolean, onPtt: (pressed: boolean) => unknown) => boolean;
  release: (onPtt: (pressed: boolean) => unknown) => boolean;
}

/** Pure press/release state machine for the push-to-talk button. */
export function createVoicePttHold(): VoicePttHold {
  let held = false;
  return {
    get held() {
      return held;
    },
    press(allowed, onPtt) {
      if (!allowed || held) return false;
      held = true;
      void Promise.resolve(onPtt(true)).then((ok) => {
        if (ok === false) held = false;
      });
      return true;
    },
    release(onPtt) {
      if (!held) return false;
      held = false;
      void onPtt(false);
      return true;
    },
  };
}

/** Validate and trim speak text, returning a local error or invoking submit. */
export function submitVoiceSpeak(
  text: string,
  onSpeak: (text: string) => unknown,
): string | null {
  const invalid = validateVoiceSpeakText(text);
  if (invalid) return invalid;
  void onSpeak(text.trim());
  return null;
}
