import { Button, SegmentedControl, Select, Slider, Switch } from "glisse";
import { Notice, Row, StatusPill } from "../ui";
import type { SettingsPanelProps } from "./types";
import { useI18n } from "../../hooks/useI18n";
import { evaluateConsent } from "../../lib/onboarding";
import { LOCALES, LOCALE_LABELS, type Locale, type MessageKey } from "../../lib/i18n";
import { THEME_MODES, type ThemeMode } from "../../lib/theme";
import { modelCanSeeDraw } from "../../lib/panels";
import { updateSettings } from "../../lib/settings";
import {
  VOICE_KEY_OPTIONS,
  VOICE_NOISE_FLOOR_ADAPT_MS,
  VOICE_PAUSE_MAX_SECONDS,
  VOICE_PAUSE_MIN_SECONDS,
  VOICE_PAUSE_STEP_SECONDS,
  VOICE_STABLE_MS,
  clampVoicePauseSeconds,
  pttAvailableForMode,
  type VoiceKey,
} from "../../lib/voice";
import { UI_CONFIRM_DEFAULT_SECONDS, UI_CONFIRM_MAX_SECONDS, UI_CONFIRM_MIN_SECONDS } from "../../lib/confirm";
import { VoiceRuntimePanel } from "../voice/VoiceRuntimePanel";

const SHORTCUT_ROWS: Array<[MessageKey, MessageKey]> = [
  ["shortcut.keys.escSingle", "shortcut.behavior.escSingle"],
  ["shortcut.keys.escDouble", "shortcut.behavior.escDouble"],
  ["shortcut.keys.escConfirm", "shortcut.behavior.escConfirm"],
  ["shortcut.keys.escHud", "shortcut.behavior.escHud"],
  ["shortcut.keys.cmdN", "shortcut.behavior.cmdN"],
  ["shortcut.keys.cmdZoom", "shortcut.behavior.cmdZoom"],
];

export function GeneralPanel({ settings, onChange, onboarding, onNavigate }: SettingsPanelProps) {
  const { t, locale } = useI18n();
  const consent = evaluateConsent(onboarding);
  const localeItems = LOCALES.map((value) => ({ value, label: LOCALE_LABELS[value] }));
  const themeItems = THEME_MODES.map((value) => ({
    value,
    label: t(`settings.general.theme.${value}`),
  }));
  return (
    <div className="gd-stack">
      <Row label={t("settings.general.language")} hint={t("settings.general.languageHint")}>
        <SegmentedControl
          aria-label={t("settings.general.language")}
          value={locale}
          onValueChange={(value) => onChange(updateSettings(settings, { locale: value as Locale }))}
          items={localeItems}
        />
      </Row>
      <Row label={t("settings.general.theme")} hint={t("settings.general.themeHint")}>
        <SegmentedControl
          aria-label={t("settings.general.theme")}
          value={settings.theme}
          onValueChange={(value) => onChange(updateSettings(settings, { theme: value as ThemeMode }))}
          items={themeItems}
        />
      </Row>
      <Row label={t("settings.general.onboarding")} hint={t("settings.general.onboardingHint")}>
        <StatusPill tone={consent.valid ? "ok" : "bad"}>
          {consent.valid ? t("app.consentRecorded") : t("app.consentRequired")}
        </StatusPill>
        <Button size="sm" variant="glass" onClick={() => onNavigate("onboarding")}>
          {t("settings.general.openOnboarding")}
        </Button>
      </Row>
    </div>
  );
}

export function SafetyPrivacyPanel({ settings, onChange }: SettingsPanelProps) {
  const { t } = useI18n();
  const update = (patch: Parameters<typeof updateSettings>[1]) => onChange(updateSettings(settings, patch));
  const modelVisible = modelCanSeeDraw(settings.captureMode, settings.privateWindow, settings.modelVisibleToggle);
  return (
    <div className="gd-stack">
      <Row
        label={t("settings.safety.confirmCountdown")}
        hint={`Default ${UI_CONFIRM_DEFAULT_SECONDS}s, clamped ${UI_CONFIRM_MIN_SECONDS}–${UI_CONFIRM_MAX_SECONDS}s. API default is 60s; /agent/task approval_seconds is 5–900s (default 300s).`}
      >
        <span className="gd-mono">{settings.confirmSeconds}s</span>
        <Slider
          aria-label="Confirmation countdown seconds"
          value={settings.confirmSeconds}
          min={UI_CONFIRM_MIN_SECONDS}
          max={UI_CONFIRM_MAX_SECONDS}
          step={1}
          onValueChange={(value) => update({ confirmSeconds: value })}
          style={{ width: 140 }}
        />
      </Row>
      <Row
        label={t("settings.safety.manualOnly")}
        hint="When on, hover may not pause the local countdown. Request-window expiry is never pausable; timeout always denies."
      >
        <Switch
          aria-label="Confirmation manualOnly"
          checked={settings.confirmManualOnly}
          onCheckedChange={(checked) => update({ confirmManualOnly: checked })}
        />
      </Row>
      <Row label={t("settings.safety.captureMode")} hint="Model-visible draw layer requires screen capture (not window capture) and a non-private target.">
        <SegmentedControl
          aria-label={t("settings.safety.captureMode")}
          value={settings.captureMode}
          onValueChange={(value) => update({ captureMode: value as typeof settings.captureMode })}
          items={[
            { value: "none", label: t("common.none") },
            { value: "screen", label: "Screen" },
            { value: "window", label: "Window" },
          ]}
        />
      </Row>
      <Row label={t("settings.safety.private")} hint="Private frames never contain the draw layer; draw sharingType is forced to .none.">
        <Switch
          aria-label={t("settings.safety.private")}
          checked={settings.privateWindow}
          onCheckedChange={(checked) => update({ privateWindow: checked })}
        />
      </Row>
      <Row
        label={t("settings.safety.modelSee")}
        hint="Default off. Effective only when captureMode=screen && !private; otherwise draw remains sharingType=.none."
      >
        <Switch
          aria-label={t("settings.safety.modelSee")}
          checked={settings.modelVisibleToggle}
          onCheckedChange={(checked) => update({ modelVisibleToggle: checked })}
        />
        <StatusPill tone={modelVisible ? "warn" : "neutral"}>
          {modelVisible ? t("settings.safety.visible") : t("settings.safety.hidden")}
        </StatusPill>
      </Row>
      <Notice tone="info">{t("settings.safety.notice")}</Notice>
    </div>
  );
}

export function VoicePanel({ settings, onChange }: SettingsPanelProps) {
  const { t } = useI18n();
  const voice = settings.voice;
  return (
    <div className="gd-stack">
      <Row
        label={t("settings.voice.key")}
        hint="Left Control default; Fn, Left/Right Option, Right Command, Off. Realtime/Skydive modes retire PTT so the same key is never shared."
      >
        <Select
          aria-label={t("settings.voice.key")}
          value={voice.key}
          onValueChange={(value) => onChange(updateSettings(settings, { voice: { ...voice, key: value as VoiceKey } }))}
          items={VOICE_KEY_OPTIONS.map((option) => ({ value: option.value, label: option.label }))}
        />
      </Row>
      <Row
        label={t("settings.voice.pause")}
        hint={`${VOICE_PAUSE_MIN_SECONDS}–${VOICE_PAUSE_MAX_SECONDS}s in ${VOICE_PAUSE_STEP_SECONDS}s steps (default 2s); requires finalized recognizer.`}
      >
        <span className="gd-mono">{clampVoicePauseSeconds(voice.pauseSeconds).toFixed(1)}s</span>
        <Slider
          aria-label="Voice pause threshold seconds"
          value={clampVoicePauseSeconds(voice.pauseSeconds)}
          min={VOICE_PAUSE_MIN_SECONDS}
          max={VOICE_PAUSE_MAX_SECONDS}
          step={VOICE_PAUSE_STEP_SECONDS}
          onValueChange={(value) =>
            onChange(updateSettings(settings, { voice: { ...voice, pauseSeconds: clampVoicePauseSeconds(value) } }))
          }
          style={{ width: 140 }}
        />
      </Row>
      <div className="gd-kv-grid">
        <div className="gd-field-value">
          <div className="gd-field-label">{t("settings.voice.stable")}</div>
          <div className="gd-field-content">{VOICE_STABLE_MS}ms (separate from pause threshold)</div>
        </div>
        <div className="gd-field-value">
          <div className="gd-field-label">{t("settings.voice.noise")}</div>
          <div className="gd-field-content">~{VOICE_NOISE_FLOOR_ADAPT_MS / 1000}s adaptive</div>
        </div>
        <div className="gd-field-value">
          <div className="gd-field-label">{t("settings.voice.ptt")}</div>
          <div className="gd-field-content">
            {pttAvailableForMode("nonRealtime") ? t("settings.voice.optional") : t("settings.voice.retired")}; realtime:{" "}
            {pttAvailableForMode("realtime") ? t("settings.voice.optional") : t("settings.voice.retired")}
          </div>
        </div>
      </div>
      <VoiceRuntimePanel />
      <Notice tone="info">{t("settings.voice.notice")}</Notice>
    </div>
  );
}

export function ShortcutsPanel() {
  const { t } = useI18n();
  return (
    <div className="gd-stack">
      <div className="gd-table-wrap">
        <table className="gd-table" aria-label={t("settings.shortcuts.tableAria")}>
          <thead>
            <tr>
              <th>{t("settings.shortcuts.input")}</th>
              <th>{t("settings.shortcuts.behavior")}</th>
            </tr>
          </thead>
          <tbody>
            {SHORTCUT_ROWS.map(([keys, behavior]) => (
              <tr key={keys}>
                <td>
                  <span className="gd-mono">{t(keys)}</span>
                </td>
                <td>{t(behavior)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <Notice tone="info">{t("settings.shortcuts.notice")}</Notice>
    </div>
  );
}
