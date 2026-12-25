import { useRef, useState } from "react";
import { Button, Select } from "glisse";
import type { VoiceState } from "../../lib/voiceStoreTypes";
import {
  VOICE_MAX_LANGUAGE_CHARS,
  VOICE_MAX_SPEAK_CHARS,
  VOICE_MAX_TTS_VOICE_CHARS,
  VOICE_MODES,
  createVoicePttHold,
  submitVoiceSpeak,
  validateVoiceSpeakText,
  type VoiceControlAvailability,
  type VoiceMode,
  type VoicePttHold,
  type VoiceStartRequest,
} from "../../lib/voiceRuntime";
import { Row } from "../ui";
import { RefreshIcon } from "../icons";
import { useI18n } from "../../hooks/useI18n";
import type { MessageKey } from "../../lib/i18n";

export interface VoiceControlsViewProps {
  state: VoiceState;
  controls: VoiceControlAvailability;
  onStart: (input?: VoiceStartRequest) => unknown;
  onStop: () => unknown;
  onCancel: () => unknown;
  onPtt: (pressed: boolean) => unknown;
  onSpeak: (text: string) => unknown;
  onClearEvents: () => void;
  onRefresh: () => void;
}

const MODE_KEYS: Record<VoiceMode, MessageKey> = {
  continuous: "voice.mode.continuous",
  ptt: "voice.mode.ptt",
};

export function VoiceControlsView({
  state,
  controls,
  onStart,
  onStop,
  onCancel,
  onPtt,
  onSpeak,
  onClearEvents,
  onRefresh,
}: VoiceControlsViewProps) {
  const { t } = useI18n();
  const { status, busy, events, pttPressed } = state;
  const preview = controls.preview;
  const [mode, setMode] = useState<VoiceMode>("continuous");
  const [language, setLanguage] = useState("");
  const [ttsVoice, setTtsVoice] = useState("");
  const [speakText, setSpeakText] = useState("");
  const [localError, setLocalError] = useState<string | null>(null);
  const pttHold = useRef<VoicePttHold | null>(null);
  if (pttHold.current === null) pttHold.current = createVoicePttHold();
  const speakChars = [...speakText].length;
  const speakInvalid = validateVoiceSpeakText(speakText) !== null;

  function handleStart() {
    const input: VoiceStartRequest = { mode };
    if (language.trim()) input.language = language.trim();
    if (ttsVoice.trim()) input.ttsVoice = ttsVoice.trim();
    void onStart(input);
  }

  function pressPtt() {
    pttHold.current?.press(controls.canPtt, onPtt);
  }

  function releasePtt() {
    pttHold.current?.release(onPtt);
  }

  function handleSpeak() {
    setLocalError(submitVoiceSpeak(speakText, onSpeak));
  }

  return (
    <>
      {localError ? (
        <div role="alert" data-testid="voice-local-error" className="gd-notice gd-notice-bad">
          {localError}
        </div>
      ) : null}

      <div className="gd-session-form">
        <Row label={t("voice.gating")} hint="continuous (VAD pause) or ptt; wake is not available (400 invalid_args).">
          <Select
            aria-label={t("voice.gatingAria")}
            value={mode}
            disabled={!controls.canEditStart}
            items={VOICE_MODES.map((value) => ({ value, label: t(MODE_KEYS[value]) }))}
            onValueChange={(value) => {
              if (value === "continuous" || value === "ptt") setMode(value);
            }}
          />
        </Row>
        <Row
          label={t("voice.sttLanguage")}
          hint={`Optional language code such as en or zh-CN (max ${VOICE_MAX_LANGUAGE_CHARS}).`}
        >
          <input
            className="gd-session-input"
            aria-label={t("voice.sttLanguage")}
            value={language}
            maxLength={VOICE_MAX_LANGUAGE_CHARS}
            disabled={!controls.canEditStart}
            placeholder="en or zh-CN"
            onChange={(event) => setLanguage(event.target.value)}
          />
        </Row>
        <Row label={t("voice.ttsVoice")} hint={`Optional helper AVSpeech voice id (max ${VOICE_MAX_TTS_VOICE_CHARS}).`}>
          <input
            className="gd-session-input"
            aria-label={t("voice.ttsVoice")}
            value={ttsVoice}
            maxLength={VOICE_MAX_TTS_VOICE_CHARS}
            disabled={!controls.canEditStart}
            placeholder="system default"
            onChange={(event) => setTtsVoice(event.target.value)}
          />
        </Row>
        <div className="gd-button-row">
          <Button
            variant="filled"
            data-testid="voice-start"
            loading={busy === "starting"}
            disabled={!controls.canStart}
            onClick={handleStart}
          >
            {t("voice.start")}
          </Button>
          <Button
            variant="glass"
            data-testid="voice-stop"
            loading={busy === "stopping"}
            disabled={!controls.canStop}
            onClick={() => void onStop()}
          >
            {t("voice.stop")}
          </Button>
          <Button
            variant="glass"
            destructive
            data-testid="voice-cancel"
            loading={busy === "cancelling"}
            disabled={!controls.canCancel}
            onClick={() => void onCancel()}
          >
            {t("voice.cancel")}
          </Button>
          <Button
            variant="glass"
            data-testid="voice-ptt"
            aria-label={t("voice.pttAria")}
            aria-pressed={pttPressed}
            disabled={!controls.canPtt}
            title={status.mode === "ptt" ? t("voice.hold") : "Start in PTT mode to use push-to-talk"}
            onPointerDown={(event) => {
              event.preventDefault();
              pressPtt();
            }}
            onPointerUp={() => releasePtt()}
            onPointerLeave={() => releasePtt()}
            onPointerCancel={() => releasePtt()}
            onKeyDown={(event) => {
              if ((event.key === " " || event.key === "Enter") && !event.repeat) {
                event.preventDefault();
                pressPtt();
              }
            }}
            onKeyUp={(event) => {
              if (event.key === " " || event.key === "Enter") {
                event.preventDefault();
                releasePtt();
              }
            }}
            onBlur={() => releasePtt()}
          >
            {pttPressed ? t("voice.release") : t("voice.hold")}
          </Button>
          <Button
            variant="glass"
            data-testid="voice-clear-events"
            disabled={events.length === 0}
            onClick={onClearEvents}
          >
            {t("voice.clearEvents")}
          </Button>
          <Button
            variant="glass"
            data-testid="voice-refresh"
            icon={<RefreshIcon />}
            onClick={onRefresh}
          >
            {t("common.refreshStatus")}
          </Button>
        </div>
      </div>

      <div className="gd-session-form">
        <Row
          label={t("voice.speakLabel")}
          hint={`1–${VOICE_MAX_SPEAK_CHARS} chars; requires a started voice session (409 voice_not_started otherwise).`}
        >
          <input
            className="gd-session-input"
            aria-label={t("voice.speakAria")}
            data-testid="voice-speak-input"
            value={speakText}
            maxLength={VOICE_MAX_SPEAK_CHARS}
            disabled={preview || busy !== "idle"}
            placeholder={t("voice.speakPlaceholder")}
            style={{ maxWidth: "none", flex: "1 1 260px" }}
            onChange={(event) => setSpeakText(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                if (controls.canSpeak && !speakInvalid) handleSpeak();
              }
            }}
          />
          <Button
            variant="glass"
            data-testid="voice-speak-button"
            loading={busy === "speaking"}
            disabled={!controls.canSpeak || busy !== "idle" || speakInvalid}
            onClick={handleSpeak}
          >
            {t("voice.speakButton")}
          </Button>
          <span className="gd-hint" data-testid="voice-speak-count">
            {speakChars}/{VOICE_MAX_SPEAK_CHARS}
          </span>
        </Row>
        {!preview && !controls.canSpeak ? (
          <div className="gd-hint">{t("voice.speakDisabled")}</div>
        ) : null}
      </div>
    </>
  );
}
