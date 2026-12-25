import { describe, expect, it } from "vitest";
import {
  DEFAULT_VOICE_KEY,
  DEFAULT_VOICE_SETTINGS,
  VOICE_KEYS,
  VOICE_KEY_OFF,
  VOICE_KEY_OPTIONS,
  VOICE_NOISE_FLOOR_ADAPT_MS,
  VOICE_PAUSE_DEFAULT_SECONDS,
  VOICE_PAUSE_MAX_SECONDS,
  VOICE_PAUSE_MIN_SECONDS,
  VOICE_STABLE_MS,
  clampVoicePauseSeconds,
  pttAvailableForMode,
  sanitizeVoiceSettings,
  voicePauseMs,
} from "./voice";

describe("voice key and pause matrix", () => {
  it("offers five keys plus Off with Left Control as default", () => {
    expect(VOICE_KEYS).toEqual(["leftControl", "fn", "leftOption", "rightOption", "rightCommand", "off"]);
    expect(VOICE_KEY_OPTIONS).toHaveLength(6);
    expect(DEFAULT_VOICE_KEY).toBe("leftControl");
    expect(VOICE_KEY_OFF).toBe("off");
    expect(DEFAULT_VOICE_SETTINGS).toEqual({ key: "leftControl", pauseSeconds: 2 });
  });

  it("clamps pause to 1–4s in 0.5s steps, default 2s", () => {
    expect([VOICE_PAUSE_MIN_SECONDS, VOICE_PAUSE_MAX_SECONDS, VOICE_PAUSE_DEFAULT_SECONDS]).toEqual([1, 4, 2]);
    expect(clampVoicePauseSeconds(0)).toBe(1);
    expect(clampVoicePauseSeconds(9)).toBe(4);
    expect(clampVoicePauseSeconds(2.2)).toBe(2);
    expect(clampVoicePauseSeconds(2.3)).toBe(2.5);
    expect(clampVoicePauseSeconds(Number.NaN)).toBe(2);
    expect(voicePauseMs({ key: "fn", pauseSeconds: 2.5 })).toBe(2500);
  });

  it("keeps STABLE_MS and noise-floor adaptation separate from pause threshold", () => {
    expect(VOICE_STABLE_MS).toBe(600);
    expect(VOICE_NOISE_FLOOR_ADAPT_MS).toBe(10_000);
    expect(VOICE_STABLE_MS).not.toBe(VOICE_PAUSE_DEFAULT_SECONDS * 1000);
  });

  it("retires PTT in realtime/Skydive modes", () => {
    expect(pttAvailableForMode("nonRealtime")).toBe(true);
    expect(pttAvailableForMode("realtime")).toBe(false);
    expect(pttAvailableForMode("realtimeSkydive")).toBe(false);
  });

  it("sanitizes persisted voice settings", () => {
    expect(sanitizeVoiceSettings(null)).toEqual(DEFAULT_VOICE_SETTINGS);
    expect(sanitizeVoiceSettings({ key: "bogus", pauseSeconds: 99 })).toEqual({ key: "leftControl", pauseSeconds: 4 });
    expect(sanitizeVoiceSettings({ key: "rightCommand", pauseSeconds: 1.5 })).toEqual({
      key: "rightCommand",
      pauseSeconds: 1.5,
    });
  });
});
