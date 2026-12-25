// Voice key / pause settings (ADR-0001 §行为不变量 17, scope E-01).

export type VoiceKey = "leftControl" | "fn" | "leftOption" | "rightOption" | "rightCommand" | "off";

export interface VoiceKeyOption {
  value: VoiceKey;
  label: string;
}

export const VOICE_KEY_OPTIONS: readonly VoiceKeyOption[] = [
  { value: "leftControl", label: "Left Control (default)" },
  { value: "fn", label: "Fn" },
  { value: "leftOption", label: "Left Option" },
  { value: "rightOption", label: "Right Option" },
  { value: "rightCommand", label: "Right Command" },
  { value: "off", label: "Off" },
];

export const VOICE_KEYS: readonly VoiceKey[] = VOICE_KEY_OPTIONS.map((option) => option.value);
export const DEFAULT_VOICE_KEY: VoiceKey = "leftControl";
export const VOICE_KEY_OFF: VoiceKey = "off";

export const VOICE_PAUSE_MIN_SECONDS = 1;
export const VOICE_PAUSE_MAX_SECONDS = 4;
export const VOICE_PAUSE_STEP_SECONDS = 0.5;
export const VOICE_PAUSE_DEFAULT_SECONDS = 2;

/** Separate from pause threshold (ADR-0001 §行为不变量 17). */
export const VOICE_STABLE_MS = 600;
export const VOICE_NOISE_FLOOR_ADAPT_MS = 10_000;

export interface VoiceSettings {
  key: VoiceKey;
  pauseSeconds: number;
}

export const DEFAULT_VOICE_SETTINGS: VoiceSettings = {
  key: DEFAULT_VOICE_KEY,
  pauseSeconds: VOICE_PAUSE_DEFAULT_SECONDS,
};

export function clampVoicePauseSeconds(seconds: number): number {
  if (!Number.isFinite(seconds)) return VOICE_PAUSE_DEFAULT_SECONDS;
  const clamped = Math.min(VOICE_PAUSE_MAX_SECONDS, Math.max(VOICE_PAUSE_MIN_SECONDS, seconds));
  const snapped = Math.round(clamped / VOICE_PAUSE_STEP_SECONDS) * VOICE_PAUSE_STEP_SECONDS;
  return Math.min(VOICE_PAUSE_MAX_SECONDS, Math.max(VOICE_PAUSE_MIN_SECONDS, snapped));
}

export function isVoiceKey(value: unknown): value is VoiceKey {
  return typeof value === "string" && (VOICE_KEYS as readonly string[]).includes(value);
}

export function sanitizeVoiceSettings(partial: unknown): VoiceSettings {
  if (!partial || typeof partial !== "object") return { ...DEFAULT_VOICE_SETTINGS };
  const record = partial as { key?: unknown; pauseSeconds?: unknown };
  return {
    key: isVoiceKey(record.key) ? record.key : DEFAULT_VOICE_KEY,
    pauseSeconds:
      typeof record.pauseSeconds === "number"
        ? clampVoicePauseSeconds(record.pauseSeconds)
        : VOICE_PAUSE_DEFAULT_SECONDS,
  };
}

/** PTT is retired in realtime/Skydive modes to avoid sharing the same key. */
export function pttAvailableForMode(mode: "realtime" | "realtimeSkydive" | "nonRealtime"): boolean {
  return mode === "nonRealtime";
}

export function voicePauseMs(settings: VoiceSettings): number {
  return Math.round(clampVoicePauseSeconds(settings.pauseSeconds) * 1000);
}
