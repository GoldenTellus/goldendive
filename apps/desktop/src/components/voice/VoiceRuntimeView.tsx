import { Button } from "glisse";
import type { ProviderConfigView } from "../../lib/providerConfig";
import type { VoiceState } from "../../lib/voiceStoreTypes";
import {
  MOCK_VOICE_DETAIL,
  VOICE_LIMITATIONS,
  voiceControlAvailability,
  voiceErrorHint,
  voiceStateLabel,
  type VoiceStartRequest,
} from "../../lib/voiceRuntime";
import { Card, FieldValue, Notice, StatusPill } from "../ui";
import { VoiceControlsView } from "./VoiceControlsView";
import { VoiceEventsView } from "./VoiceEventsView";

export interface VoiceRuntimeViewProps {
  state: VoiceState;
  provider?: ProviderConfigView | null;
  onStart: (input?: VoiceStartRequest) => unknown;
  onStop: () => unknown;
  onCancel: () => unknown;
  onPtt: (pressed: boolean) => unknown;
  onSpeak: (text: string) => unknown;
  onRefresh: () => unknown;
  onClearEvents: () => unknown;
  onDismissError: () => unknown;
  className?: string;
}

function sttReadiness(provider: ProviderConfigView | null | undefined, preview: boolean): {
  tone: "ok" | "warn" | "bad" | "neutral";
  label: string;
  text: string;
} {
  if (preview) {
    return {
      tone: "neutral",
      label: "preview",
      text: "Web preview mock: STT provider config is not loaded",
    };
  }
  if (!provider) return { tone: "neutral", label: "loading", text: "Provider config not loaded" };
  if (provider.state === "mock") {
    return {
      tone: "neutral",
      label: "preview",
      text: "Web preview mock: provider config not loaded",
    };
  }
  if (provider.state === "unavailable") {
    return {
      tone: "warn",
      label: "unavailable",
      text: `Provider config unavailable${provider.error ? `: ${provider.error}` : ""}`,
    };
  }
  const selected =
    provider.providers.find((entry) => entry.name === provider.selectedProvider) ??
    provider.providers[0] ??
    null;
  if (!selected) {
    return { tone: "warn", label: "not configured", text: `No STT provider configured (${provider.state})` };
  }
  return {
    tone: selected.keyPresent ? "ok" : "warn",
    label: selected.keyPresent ? "ready" : "key missing",
    text: `${selected.name} · ${selected.model} · ${selected.keyPresent ? "key present" : "key missing"} · env ${selected.apiKeyEnv ?? "(unset)"}`,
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
  onRefresh,
  onClearEvents,
  onDismissError,
  className,
}: VoiceRuntimeViewProps) {
  const { status, source, busy, events, error, errorCode, errorStatus } = state;
  const controls = voiceControlAvailability(status, source, busy);
  const preview = controls.preview;
  const stt = sttReadiness(provider, preview);
  const errorHint = voiceErrorHint(errorCode);

  return (
    <Card
      title="Voice runtime"
      subtitle="Helper capture → cloud STT → VoiceRunner/bridge → helper AVSpeech TTS · voice://event stream"
      badge={
        <>
          <StatusPill tone={controls.stateTone}>{voiceStateLabel(status.state)}</StatusPill>
          <StatusPill tone={preview ? "warn" : "info"}>{preview ? "web preview mock" : "Tauri backend"}</StatusPill>
        </>
      }
      testId="voice-runtime"
      className={className}
    >
      {preview ? (
        <div data-testid="voice-preview-notice">
          <Notice tone="warn">{MOCK_VOICE_DETAIL} Controls are disabled; voice never auto-starts.</Notice>
        </div>
      ) : null}
      {state.loading ? <Notice tone="info">Loading voice status from the Tauri backend…</Notice> : null}

      {error ? (
        <Notice tone="bad">
          <div role="alert" data-testid="voice-error">
            Voice error{errorStatus ? ` (${errorStatus})` : ""}
            {errorCode ? ` ${errorCode}` : ""}: {error}
            {errorHint ? <div className="gd-hint">{errorHint}</div> : null}
          </div>
          <Button size="sm" variant="glass" onClick={onDismissError}>
            Dismiss error
          </Button>
        </Notice>
      ) : null}
      {!preview && !status.helperAvailable && !status.engineReady ? (
        <Notice tone="bad">
          Helper unavailable{status.helperCode ? ` (${status.helperCode})` : ""}: capture/STT/TTS cannot start. Start
          the helper from Settings › Helper process and grant Microphone permission.
        </Notice>
      ) : null}
      {!preview && status.state === "permission_denied" ? (
        <Notice tone="bad">Microphone permission denied: grant it in System Settings, then start again.</Notice>
      ) : null}
      {!preview && status.state === "degraded" ? (
        <Notice tone="warn">Voice is degraded (capture/STT/TTS fallback); see event errors below.</Notice>
      ) : null}
      {!preview && status.state === "failed" && !error ? (
        <Notice tone="bad">Voice session failed; see the bounded event log for the structured reason.</Notice>
      ) : null}

      <div className="gd-kv-grid" style={{ marginTop: 12 }}>
        <FieldValue
          label="Source / live status"
          testId="voice-source"
          value={
            <StatusPill tone={preview ? "warn" : "info"}>
              {preview ? "mock (no live voice)" : "Tauri live voice service"}
            </StatusPill>
          }
        />
        <FieldValue
          label="State"
          testId="voice-state"
          value={
            <>
              <StatusPill tone={controls.stateTone}>{voiceStateLabel(status.state)}</StatusPill>{" "}
              <span className="gd-mono">
                {status.active ? "active" : "inactive"} · {status.engineReady ? "engine ready" : "engine not started"}
                {status.muted ? " · muted" : ""} · mode {status.mode ?? "—"} · pending turns {status.pendingTurns}
              </span>
            </>
          }
        />
        <FieldValue
          label="Helper availability"
          testId="voice-helper"
          value={
            <>
              <StatusPill tone={status.helperAvailable ? "ok" : "bad"}>
                {status.helperAvailable ? "available" : "unavailable"}
              </StatusPill>{" "}
              <span className="gd-mono">{status.helperCode ?? "ok"}</span>
            </>
          }
        />
        <FieldValue
          label="STT readiness / provider"
          testId="voice-stt"
          value={
            <>
              <StatusPill tone={stt.tone}>{stt.label}</StatusPill> <span>{stt.text}</span>
            </>
          }
        />
        <FieldValue
          label="TTS / playback"
          testId="voice-tts"
          value={
            <>
              Helper AVSpeech (system voice or requested TTS voice id) ·{" "}
              {status.helperAvailable ? "helper available" : "helper unavailable / fallback events"}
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

      <VoiceEventsView events={events} />

      <div data-testid="voice-limitations">
        <div className="gd-field-label">Limitations</div>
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
