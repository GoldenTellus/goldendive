import { Button, SegmentedControl, Select, Slider, Switch } from "glisse";
import { Notice, Row, StatusPill } from "../ui";
import type { SettingsPanelProps } from "./types";
import { evaluateConsent } from "../../lib/onboarding";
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

const SHORTCUT_ROWS: Array<[string, string]> = [
  ["Esc (single)", "Stop speech + clear ink (does not stop listening/task)"],
  ["Esc twice within 1s", "killAll: stop task/approval/capture; label → paused; listening → paused"],
  ["Esc (confirm)", "Deny; Return = default cancel; Allow once has no Return shortcut"],
  ["Esc (HUD)", "Stop listening → stop run → close HUD"],
  ["⌘N", "New task"],
  ["⌘= / ⌘+ / ⌘− / ⌘0", "HUD scale 70–160% (10% step) / reset to 100%"],
];

export function GeneralPanel({ onboarding, onNavigate }: SettingsPanelProps) {
  const consent = evaluateConsent(onboarding);
  return (
    <div className="gd-stack">
      <Row label="Language" hint="English is implemented in this shell; zh-Hans / zh-Hant translation is still pending (scope H-04 gap).">
        <StatusPill tone="neutral">English</StatusPill>
      </Row>
      <Row label="Theme" hint="Dark Glisse theme via data-theme=dark and --lg-* variables; the light theme is a later pass.">
        <StatusPill tone="neutral">Dark (Glisse)</StatusPill>
      </Row>
      <Row
        label="Onboarding & consent"
        hint="Consent is recorded on the onboarding gate; session and frame capture stay blocked until it is valid."
      >
        <StatusPill tone={consent.valid ? "ok" : "bad"}>
          {consent.valid ? "consent recorded" : "consent required"}
        </StatusPill>
        <Button size="sm" variant="glass" onClick={() => onNavigate("onboarding")}>
          Open onboarding
        </Button>
      </Row>
    </div>
  );
}

export function SafetyPrivacyPanel({ settings, onChange }: SettingsPanelProps) {
  const update = (patch: Parameters<typeof updateSettings>[1]) => onChange(updateSettings(settings, patch));
  const modelVisible = modelCanSeeDraw(settings.captureMode, settings.privateWindow, settings.modelVisibleToggle);
  return (
    <div className="gd-stack">
      <Row
        label="UI confirmation countdown"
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
        label="manualOnly confirmation"
        hint="When on, hover may not pause the local countdown. Request-window expiry is never pausable; timeout always denies."
      >
        <Switch
          aria-label="Confirmation manualOnly"
          checked={settings.confirmManualOnly}
          onCheckedChange={(checked) => update({ confirmManualOnly: checked })}
        />
      </Row>
      <Row label="Capture mode" hint="Model-visible draw layer requires screen capture (not window capture) and a non-private target.">
        <SegmentedControl
          aria-label="Capture mode"
          value={settings.captureMode}
          onValueChange={(value) => update({ captureMode: value as typeof settings.captureMode })}
          items={[
            { value: "none", label: "None" },
            { value: "screen", label: "Screen" },
            { value: "window", label: "Window" },
          ]}
        />
      </Row>
      <Row label="Private window" hint="Private frames never contain the draw layer; draw sharingType is forced to .none.">
        <Switch
          aria-label="Private window"
          checked={settings.privateWindow}
          onCheckedChange={(checked) => update({ privateWindow: checked })}
        />
      </Row>
      <Row
        label="Let model see overlay / draw layer"
        hint="Default off. Effective only when captureMode=screen && !private; otherwise draw remains sharingType=.none."
      >
        <Switch
          aria-label="Let model see overlay draw layer"
          checked={settings.modelVisibleToggle}
          onCheckedChange={(checked) => update({ modelVisibleToggle: checked })}
        />
        <StatusPill tone={modelVisible ? "warn" : "neutral"}>{modelVisible ? "visible" : "hidden"}</StatusPill>
      </Row>
      <Notice tone="info">
        Overlay/draw/island/confirm/point/permission-helper are explicitly sharingType=.none. HUD/output remain
        PoC-pending and conservatively readOnly; runtime probes are not run in this shell. No system TCC, driver or
        permission changes are made from Settings.
      </Notice>
    </div>
  );
}

export function VoicePanel({ settings, onChange }: SettingsPanelProps) {
  const voice = settings.voice;
  return (
    <div className="gd-stack">
      <Row
        label="Voice key"
        hint="Left Control default; Fn, Left/Right Option, Right Command, Off. Realtime/Skydive modes retire PTT so the same key is never shared."
      >
        <Select
          aria-label="Voice key"
          value={voice.key}
          onValueChange={(value) => onChange(updateSettings(settings, { voice: { ...voice, key: value as VoiceKey } }))}
          items={VOICE_KEY_OPTIONS.map((option) => ({ value: option.value, label: option.label }))}
        />
      </Row>
      <Row
        label="Voice pause threshold"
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
          <div className="gd-field-label">STABLE_MS</div>
          <div className="gd-field-content">{VOICE_STABLE_MS}ms (separate from pause threshold)</div>
        </div>
        <div className="gd-field-value">
          <div className="gd-field-label">Noise floor</div>
          <div className="gd-field-content">~{VOICE_NOISE_FLOOR_ADAPT_MS / 1000}s adaptive</div>
        </div>
        <div className="gd-field-value">
          <div className="gd-field-label">PTT (non-realtime)</div>
          <div className="gd-field-content">{pttAvailableForMode("nonRealtime") ? "optional" : "retired"}; realtime: {pttAvailableForMode("realtime") ? "optional" : "retired"}</div>
        </div>
      </div>
      <VoiceRuntimePanel />
      <Notice tone="info">
        Voice key/pause settings persist locally. Live capture, cloud STT and helper TTS runtime status/controls are in
        the Voice runtime card above; hotkey capture, waveform rendering and local STT models are not wired in this
        shell. Stopping listening never stops a running task.
      </Notice>
    </div>
  );
}

export function ShortcutsPanel() {
  return (
    <div className="gd-stack">
      <div className="gd-table-wrap">
        <table className="gd-table" aria-label="Shortcut reference">
          <thead>
            <tr>
              <th>Input</th>
              <th>Behavior</th>
            </tr>
          </thead>
          <tbody>
            {SHORTCUT_ROWS.map(([keys, behavior]) => (
              <tr key={keys}>
                <td>
                  <span className="gd-mono">{keys}</span>
                </td>
                <td>{behavior}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <Notice tone="info">
        Shortcut recording/conflict detection and custom rebinding are not implemented in this shell. The reference above
        matches the behavior implemented in the state modules and demo controls.
      </Notice>
    </div>
  );
}
