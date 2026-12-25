import { Button } from "glisse";
import type { ProviderConfigView } from "../../lib/providerConfig";
import type { VoiceState } from "../../lib/voiceStoreTypes";
import {
  MOCK_VOICE_DETAIL,
  VOICE_LIMITATIONS,
  voiceControlAvailability,
  voiceErrorHint,
  voiceStateLabel,
  type VoiceDispatchMode,
  type VoiceStartRequest,
} from "../../lib/voiceRuntime";
import { Card, FieldValue, Notice, StatusPill } from "../ui";
import { VoiceControlsView } from "./VoiceControlsView";
import { VoiceEventsView } from "./VoiceEventsView";
import { VoiceTurnsView } from "./VoiceTurnsView";
import { useI18n, type I18nValue } from "../../hooks/useI18n";
import type { MessageKey } from "../../lib/i18n";

const VOICE_STATE_KEYS: Record<string, MessageKey> = {
  idle: "voice.stateLabel.idle",
  running: "voice.stateLabel.running",
  starting: "voice.stateLabel.starting",
  stopping: "voice.stateLabel.stopping",
  degraded: "voice.stateLabel.degraded",
  stopped: "voice.stateLabel.stopped",
  failed: "voice.stateLabel.failed",
  permission_denied: "voice.stateLabel.permission_denied",
};

function voiceStateLabelI18n(state: string, t: I18nValue["t"]): string {
  const key = VOICE_STATE_KEYS[state];
  return key ? t(key) : voiceStateLabel(state);
}

export interface VoiceRuntimeViewProps {
  state: VoiceState;
  provider?: ProviderConfigView | null;
  onStart: (input?: VoiceStartRequest) => unknown;
  onStop: () => unknown;
  onCancel: () => unknown;
  onPtt: (pressed: boolean) => unknown;
  onSpeak: (text: string) => unknown;
  onDispatchTurns?: (turnIds: number[], mode: VoiceDispatchMode) => unknown;
  onRefresh: () => unknown;
  onClearEvents: () => unknown;
  onDismissError: () => unknown;
  className?: string;
}

function sttReadiness(provider: ProviderConfigView | null | undefined, preview: boolean, t: I18nValue["t"]): {
  tone: "ok" | "warn" | "bad" | "neutral";
  label: string;
  text: string;
} {
  if (preview) {
    return {
      tone: "neutral",
      label: t("voice.label.preview"),
      text: t("voice.sttPreviewText"),
    };
  }
  if (!provider) return { tone: "neutral", label: t("voice.label.loading"), text: t("voice.providerNotLoaded") };
  if (provider.state === "mock") {
    return {
      tone: "neutral",
      label: t("voice.label.preview"),
      text: "Web preview mock: provider config not loaded",
    };
  }
  if (provider.state === "unavailable") {
    return {
      tone: "warn",
      label: t("common.unavailable"),
      text: `Provider config unavailable${provider.error ? `: ${provider.error}` : ""}`,
    };
  }
  const selected =
    provider.providers.find((entry) => entry.name === provider.selectedProvider) ??
    provider.providers[0] ??
    null;
  if (!selected) {
    return { tone: "warn", label: t("voice.label.notConfigured"), text: t("voice.noSttProvider", { state: provider.state }) };
  }
  return {
    tone: selected.keyPresent ? "ok" : "warn",
    label: selected.keyPresent ? t("voice.ready") : t("voice.keyMissing"),
    text: `${selected.name} · ${selected.model} · ${
      selected.keyPresent ? t("voice.keyPresent") : t("voice.keyMissing")
    } · env ${selected.apiKeyEnv ?? "(unset)"}`,
  };
}

export function VoiceRuntimeView({
  state,
  provider,
  onStart,
  onStop,
  onCancel,
  onPtt,
  onSpeak,
  onDispatchTurns,
  onRefresh,
  onClearEvents,
  onDismissError,
  className,
}: VoiceRuntimeViewProps) {
  const { t } = useI18n();
  const { status, source, busy, events, error, errorCode, errorStatus } = state;
  const controls = voiceControlAvailability(status, source, busy);
  const preview = controls.preview;
  const stt = sttReadiness(provider, preview, t);
  const errorHint = voiceErrorHint(errorCode);

  return (
    <Card
      title={t("voice.title")}
      subtitle={t("voice.subtitle")}
      badge={
        <>
          <StatusPill tone={controls.stateTone}>{voiceStateLabelI18n(status.state, t)}</StatusPill>
          <StatusPill tone={preview ? "warn" : "info"}>
            {preview ? t("voice.webPreviewMock") : t("voice.tauriBackend")}
          </StatusPill>
        </>
      }
      testId="voice-runtime"
      className={className}
    >
      {preview ? (
        <div data-testid="voice-preview-notice">
          <Notice tone="warn">
            {MOCK_VOICE_DETAIL}
            {t("voice.previewControls")}
          </Notice>
        </div>
      ) : null}
      {state.loading ? <Notice tone="info">{t("voice.loading")}</Notice> : null}

      {error ? (
        <Notice tone="bad">
          <div role="alert" data-testid="voice-error">
            {t("voice.error")}
            {errorStatus ? ` (${errorStatus})` : ""}
            {errorCode ? ` ${errorCode}` : ""}: {error}
            {errorHint ? <div className="gd-hint">{errorHint}</div> : null}
          </div>
          <Button size="sm" variant="glass" onClick={onDismissError}>
            {t("voice.dismissError")}
          </Button>
        </Notice>
      ) : null}
      {!preview && !status.helperAvailable && !status.engineReady ? (
        <Notice tone="bad">
          {t("voice.helperUnavailable")}
          {status.helperCode ? ` (${status.helperCode})` : ""}: capture/STT/TTS cannot start. Start the helper from
          Settings › Helper process and grant Microphone permission.
        </Notice>
      ) : null}
      {!preview && status.state === "permission_denied" ? (
        <Notice tone="bad">{t("voice.permissionDenied")}</Notice>
      ) : null}
      {!preview && status.state === "degraded" ? (
        <Notice tone="warn">{t("voice.degraded")}</Notice>
      ) : null}
      {!preview && status.state === "failed" && !error ? (
        <Notice tone="bad">{t("voice.failed")}</Notice>
      ) : null}

      <div className="gd-kv-grid" style={{ marginTop: 12 }}>
        <FieldValue
          label={t("voice.source")}
          testId="voice-source"
          value={
            <StatusPill tone={preview ? "warn" : "info"}>
              {preview ? t("voice.mockNoLive") : t("voice.tauriLive")}
            </StatusPill>
          }
        />
        <FieldValue
          label={t("voice.state")}
          testId="voice-state"
          value={
            <>
              <StatusPill tone={controls.stateTone}>{voiceStateLabelI18n(status.state, t)}</StatusPill>{" "}
              <span className="gd-mono">
                {status.active ? t("voice.active") : t("voice.inactive")} ·{" "}
                {status.engineReady ? t("voice.engineReady") : t("voice.engineNotStarted")}
                {status.muted ? ` · ${t("voice.muted")}` : ""} · mode {status.mode ?? "—"} · pending turns{" "}
                {status.pendingTurns}
              </span>
            </>
          }
        />
        <FieldValue
          label={t("voice.helper")}
          testId="voice-helper"
          value={
            <>
              <StatusPill tone={status.helperAvailable ? "ok" : "bad"}>
                {status.helperAvailable ? t("common.available") : t("common.unavailable")}
              </StatusPill>{" "}
              <span className="gd-mono">{status.helperCode ?? "ok"}</span>
            </>
          }
        />
        <FieldValue
          label={t("voice.stt")}
          testId="voice-stt"
          value={
            <>
              <StatusPill tone={stt.tone}>{stt.label}</StatusPill> <span>{stt.text}</span>
            </>
          }
        />
        <FieldValue
          label={t("voice.tts")}
          testId="voice-tts"
          value={
            <>
              {t("voice.ttsValue", {
                status: status.helperAvailable ? t("voice.helperAvailable") : t("voice.helperUnavailableFallback"),
              })}
            </>
          }
        />
      </div>

      <VoiceControlsView
        state={state}
        controls={controls}
        onStart={onStart}
        onStop={onStop}
        onCancel={onCancel}
        onPtt={onPtt}
        onSpeak={onSpeak}
        onClearEvents={onClearEvents}
        onRefresh={onRefresh}
      />

      <VoiceTurnsView state={state} onDispatchTurns={onDispatchTurns ?? (() => {})} />

      <VoiceEventsView events={events} />

      <div data-testid="voice-limitations">
        <div className="gd-field-label">{t("voice.limitations")}</div>
        <ul className="gd-list" style={{ marginTop: 6 }}>
          {VOICE_LIMITATIONS.map((item) => (
            <li key={item} className="gd-list-item">
              {item}
            </li>
          ))}
        </ul>
      </div>
    </Card>
  );
}
