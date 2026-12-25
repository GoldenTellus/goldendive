import { describe, expect, it } from "vitest";
import { SETTINGS_STORAGE_KEY, defaultSettings, loadSettings, sanitizeSettings, saveSettings, updateSettings } from "./settings";
import { createMemoryStorage } from "./storage";

describe("shell settings", () => {
  it("defaults to safe values (model-visible off, no capture, point off)", () => {
    const defaults = defaultSettings();
    expect(defaults).toMatchObject({
      confirmSeconds: 3,
      confirmManualOnly: false,
      modelVisibleToggle: false,
      captureMode: "none",
      privateWindow: false,
      outputSeconds: 20,
      voice: { key: "leftControl", pauseSeconds: 2 },
      point: { enabled: false, pointerContext: true, ringSeconds: 6 },
    });
  });

  it("clamps and sanitizes persisted values", () => {
    const sanitized = sanitizeSettings({
      confirmSeconds: 99,
      confirmManualOnly: 1,
      modelVisibleToggle: true,
      captureMode: "bogus",
      privateWindow: true,
      voice: { key: "nope", pauseSeconds: 0 },
      point: { enabled: true, pointerContext: false, ringSeconds: 500 },
    });
    expect(sanitized).toEqual({
      schemaVersion: 1,
      confirmSeconds: 10,
      confirmManualOnly: true,
      modelVisibleToggle: true,
      captureMode: "none",
      privateWindow: true,
      outputSeconds: 20,
      voice: { key: "leftControl", pauseSeconds: 1 },
      point: { enabled: true, pointerContext: false, ringSeconds: 30 },
    });
    expect(sanitizeSettings(null)).toEqual(defaultSettings());
  });

  it("round-trips through storage and survives corrupt JSON", () => {
    const storage = createMemoryStorage();
    expect(loadSettings(storage)).toEqual(defaultSettings());
    const next = updateSettings(defaultSettings(), { confirmSeconds: 5, captureMode: "screen", modelVisibleToggle: true });
    expect(saveSettings(next, storage)).toBe(true);
    expect(storage.getItem(SETTINGS_STORAGE_KEY)).toContain('"confirmSeconds":5');
    expect(loadSettings(storage)).toEqual(next);
    storage.setItem(SETTINGS_STORAGE_KEY, "{not json");
    expect(loadSettings(storage)).toEqual(defaultSettings());
  });

  it("updateSettings re-sanitizes patches", () => {
    const next = updateSettings(defaultSettings(), { confirmSeconds: 0 });
    expect(next.confirmSeconds).toBe(1);
  });
});
