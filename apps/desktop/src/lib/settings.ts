// Shell settings: persisted locally, clamped and sanitized.

import { StorageLike, readJson, writeJson } from "./storage";
import { CaptureMode } from "./panels";
import { clampUiConfirmSeconds } from "./confirm";
import { OUTPUT_CARD_DEFAULT_SECONDS, clampOutputCardSeconds } from "./outputCard";
import { VoiceSettings, sanitizeVoiceSettings } from "./voice";
import { isLocale, type Locale } from "./i18n";
import { DEFAULT_THEME_MODE, isThemeMode, type ThemeMode } from "./theme";
import {
  POINT_RING_DEFAULT_SECONDS,
  clampRingSeconds,
} from "./point";

export const SETTINGS_STORAGE_KEY = "goldendive.settings.v1";

export interface PointSettings {
  enabled: boolean;
  pointerContext: boolean;
  ringSeconds: number;
}

export interface DesktopSettings {
  schemaVersion: 1;
  confirmSeconds: number;
  confirmManualOnly: boolean;
  modelVisibleToggle: boolean;
  captureMode: CaptureMode;
  privateWindow: boolean;
  outputSeconds: number;
  voice: VoiceSettings;
  point: PointSettings;
  /** Explicit UI language; null follows the system language. */
  locale: Locale | null;
  /** Appearance preference; "system" follows prefers-color-scheme. */
  theme: ThemeMode;
}

export function defaultSettings(): DesktopSettings {
  return {
    schemaVersion: 1,
    confirmSeconds: 3,
    confirmManualOnly: false,
    modelVisibleToggle: false,
    captureMode: "none",
    privateWindow: false,
    outputSeconds: OUTPUT_CARD_DEFAULT_SECONDS,
    voice: { key: "leftControl", pauseSeconds: 2 },
    point: { enabled: false, pointerContext: true, ringSeconds: POINT_RING_DEFAULT_SECONDS },
    locale: null,
    theme: DEFAULT_THEME_MODE,
  };
}

function isCaptureMode(value: unknown): value is CaptureMode {
  return value === "none" || value === "screen" || value === "window";
}

export function sanitizeSettings(raw: unknown): DesktopSettings {
  const base = defaultSettings();
  if (!raw || typeof raw !== "object") return base;
  const record = raw as Record<string, unknown>;
  const pointRaw = record.point && typeof record.point === "object" ? (record.point as Record<string, unknown>) : {};
  return {
    schemaVersion: 1,
    confirmSeconds:
      typeof record.confirmSeconds === "number" ? clampUiConfirmSeconds(record.confirmSeconds) : base.confirmSeconds,
    confirmManualOnly: Boolean(record.confirmManualOnly),
    modelVisibleToggle: Boolean(record.modelVisibleToggle),
    captureMode: isCaptureMode(record.captureMode) ? record.captureMode : base.captureMode,
    privateWindow: Boolean(record.privateWindow),
    outputSeconds:
      typeof record.outputSeconds === "number" ? clampOutputCardSeconds(record.outputSeconds) : base.outputSeconds,
    voice: sanitizeVoiceSettings(record.voice),
    point: {
      enabled: Boolean(pointRaw.enabled),
      pointerContext: pointRaw.pointerContext === undefined ? base.point.pointerContext : Boolean(pointRaw.pointerContext),
      ringSeconds:
        typeof pointRaw.ringSeconds === "number" ? clampRingSeconds(pointRaw.ringSeconds) : base.point.ringSeconds,
    },
    locale: isLocale(record.locale) ? record.locale : null,
    theme: isThemeMode(record.theme) ? record.theme : DEFAULT_THEME_MODE,
  };
}

export function loadSettings(storage: StorageLike | null): DesktopSettings {
  return sanitizeSettings(readJson(storage, SETTINGS_STORAGE_KEY));
}

export function saveSettings(settings: DesktopSettings, storage: StorageLike | null): boolean {
  return writeJson(storage, SETTINGS_STORAGE_KEY, settings);
}

export function updateSettings(
  settings: DesktopSettings,
  patch: Partial<DesktopSettings>,
): DesktopSettings {
  return sanitizeSettings({ ...settings, ...patch });
}
