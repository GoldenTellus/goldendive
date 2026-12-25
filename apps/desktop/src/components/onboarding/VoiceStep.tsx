import { Select, Slider } from "glisse";
import { Notice, Row } from "../ui";
import type { OnboardingState } from "../../lib/onboarding";
import { updateVoiceSettings } from "../../lib/onboarding";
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

export function VoiceStep({
  state,
  onChange,
}: {
  state: OnboardingState;
  onChange: (next: OnboardingState) => void;
}) {
  const voice = state.voice;
  return (
    <div className="gd-stack">
      <Row
        label="Voice key"
        hint="Default is Left Control. Options: Left Control, Fn, Left Option, Right Option, Right Command, Off."
      >
        <Select
          aria-label="Voice key"
          value={voice.key}
          onValueChange={(value) => onChange(updateVoiceSettings(state, { ...voice, key: value as VoiceKey }))}
          items={VOICE_KEY_OPTIONS.map((option) => ({ value: option.value, label: option.label }))}
        />
      </Row>
      <Row
        label="Voice-mode pause threshold"
        hint={`${VOICE_PAUSE_MIN_SECONDS}–${VOICE_PAUSE_MAX_SECONDS}s in ${VOICE_PAUSE_STEP_SECONDS}s steps (default 2s); requires a finalized recognizer.`}
      >
        <span className="gd-mono" data-testid="voice-pause-value">
          {clampVoicePauseSeconds(voice.pauseSeconds).toFixed(1)}s
        </span>
        <Slider
          aria-label="Voice pause seconds"
          value={clampVoicePauseSeconds(voice.pauseSeconds)}
          min={VOICE_PAUSE_MIN_SECONDS}
          max={VOICE_PAUSE_MAX_SECONDS}
          step={VOICE_PAUSE_STEP_SECONDS}
          onValueChange={(value) =>
            onChange(updateVoiceSettings(state, { ...voice, pauseSeconds: clampVoicePauseSeconds(value) }))
          }
          style={{ width: 150 }}
        />
      </Row>
      <div className="gd-kv-grid">
        <div className="gd-field-value">
          <div className="gd-field-label">STABLE_MS</div>
          <div className="gd-field-content">{VOICE_STABLE_MS}ms — early-dispatch stability, kept separate from pause threshold</div>
        </div>
        <div className="gd-field-value">
          <div className="gd-field-label">Noise floor</div>
          <div className="gd-field-content">~{VOICE_NOISE_FLOOR_ADAPT_MS / 1000}s adaptive noise floor</div>
        </div>
        <div className="gd-field-value">
          <div className="gd-field-label">PTT availability</div>
          <div className="gd-field-content">
            non-realtime: {pttAvailableForMode("nonRealtime") ? "available" : "retired"} · realtime/Skydive:{" "}
            {pttAvailableForMode("realtime") ? "available" : "retired (same key never shared)"}
          </div>
        </div>
      </div>
      <Notice tone="info">
        Voice capture, speech recognition, TTS and hotkeys are not wired in this shell. Settings are saved locally so the
        full backend can consume them when wired. A paused listening state never stops an active task.
      </Notice>
    </div>
  );
}
