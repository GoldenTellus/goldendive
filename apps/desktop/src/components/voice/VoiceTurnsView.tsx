import { useState } from "react";
import { Button, Select } from "glisse";
import type { VoiceState } from "../../lib/voiceStoreTypes";
import {
  VOICE_DISPATCH_MODES,
  VOICE_TURN_LIMIT,
  voiceDispatchAvailability,
  voiceErrorHint,
  type VoiceDispatchMode,
} from "../../lib/voiceRuntime";
import { Row, StatusPill } from "../ui";
import { useI18n } from "../../hooks/useI18n";
import type { MessageKey } from "../../lib/i18n";

const MODE_KEYS: Record<VoiceDispatchMode, MessageKey> = {
  "dry-run": "voice.dispatchMode.dryRun",
  background: "voice.dispatchMode.background",
};

export interface VoiceTurnsViewProps {
  state: VoiceState;
  onDispatchTurns: (turnIds: number[], mode: VoiceDispatchMode) => unknown;
}

export function VoiceTurnsView({ state, onDispatchTurns }: VoiceTurnsViewProps) {
  const { t } = useI18n();
  const { status, source, busy, turns, lastDispatch } = state;
  const [mode, setMode] = useState<VoiceDispatchMode>("dry-run");
  const { preview, running, canDispatch } = voiceDispatchAvailability(
    status,
    source,
    busy,
    turns.length,
  );
  const latest = turns[turns.length - 1] ?? null;

  return (
    <div className="gd-stack" style={{ gap: 10 }} data-testid="voice-turns">
      <div className="gd-task-row-top">
        <div className="gd-field-label">{t("voice.turnsTitle")}</div>
        <StatusPill tone="neutral">
          {t("voice.turnsBounded", { count: turns.length, limit: VOICE_TURN_LIMIT })}
        </StatusPill>
      </div>
      <div className="gd-hint">{t("voice.turnsHint")}</div>

      <div className="gd-session-form">
        <Row label={t("voice.dispatchMode")} hint={t("voice.dispatchModeHint")}>
          <Select
            aria-label={t("voice.dispatchModeAria")}
            value={mode}
            disabled={preview || busy !== "idle"}
            items={VOICE_DISPATCH_MODES.map((value) => ({ value, label: t(MODE_KEYS[value]) }))}
            onValueChange={(value) => {
              if (value === "dry-run" || value === "background") setMode(value);
            }}
          />
          <Button
            variant="filled"
            data-testid="voice-dispatch-last"
            loading={busy === "dispatching"}
            disabled={!canDispatch || latest === null}
            onClick={() => {
              if (latest) void onDispatchTurns([latest.utteranceId], mode);
            }}
          >
            {t("voice.dispatchLast")}
          </Button>
        </Row>
      </div>

      {preview ? (
        <div className="gd-hint" data-testid="voice-dispatch-preview">
          {t("voice.dispatchPreview")}
        </div>
      ) : null}
      {!preview && !running ? (
        <div className="gd-hint" data-testid="voice-dispatch-not-running">
          {t("voice.dispatchNotRunning")}
        </div>
      ) : null}

      {turns.length === 0 ? (
        <div className="gd-hint" data-testid="voice-turns-empty">
          {t("voice.turnsEmpty")}
        </div>
      ) : (
        <ul className="gd-list" style={{ marginTop: 6 }}>
          {turns
            .slice()
            .reverse()
            .map((turn) => (
              <li
                key={turn.utteranceId}
                className="gd-list-item"
                data-testid="voice-turn-item"
                data-utterance-id={turn.utteranceId}
              >
                <StatusPill tone="info">
                  {t("voice.turnBadge", { id: turn.utteranceId })}
                </StatusPill>{" "}
                <span>{turn.text}</span>
                <span className="gd-hint">
                  {" "}
                  · source {turn.source} · {turn.atMs}ms
                </span>{" "}
                <Button
                  size="sm"
                  variant="glass"
                  data-testid="voice-dispatch-turn"
                  data-utterance-id={turn.utteranceId}
                  loading={busy === "dispatching"}
                  disabled={!canDispatch}
                  onClick={() => void onDispatchTurns([turn.utteranceId], mode)}
                >
                  {t("voice.dispatchTurn")}
                </Button>
              </li>
            ))}
        </ul>
      )}

      {lastDispatch ? (
        <div data-testid="voice-dispatch-results" aria-live="polite">
          <div className="gd-field-label">
            {t("voice.dispatchResults", { mode: lastDispatch.mode })}
          </div>
          <ul className="gd-list" style={{ marginTop: 6 }}>
            {lastDispatch.turns.map((turn) => (
              <li
                key={`dispatch-${turn.utteranceId}`}
                className="gd-list-item"
                data-testid="voice-dispatch-result"
                data-utterance-id={turn.utteranceId}
              >
                {turn.task ? (
                  <>
                    <StatusPill tone={turn.task.status === "done" ? "ok" : turn.task.error ? "bad" : "info"}>
                      {turn.task.status}
                    </StatusPill>{" "}
                    <span>{turn.task.summary}</span>
                    <span className="gd-hint">
                      {" "}
                      · {turn.task.taskId} · {turn.task.mode}
                    </span>
                    {turn.task.error ? (
                      <span>
                        {" "}
                        · {turn.task.error.code}: {turn.task.error.message}
                      </span>
                    ) : null}
                  </>
                ) : (
                  <>
                    <StatusPill tone="bad">{turn.error?.code ?? "error"}</StatusPill>{" "}
                    <span>{turn.error?.message ?? t("voice.dispatchUnknownError")}</span>
                    {turn.error ? (
                      <span className="gd-hint"> · status {turn.error.status}</span>
                    ) : null}
                    {turn.error && voiceErrorHint(turn.error.code) ? (
                      <div className="gd-hint">{voiceErrorHint(turn.error.code)}</div>
                    ) : null}
                  </>
                )}
              </li>
            ))}
          </ul>
        </div>
      ) : null}

      <div className="gd-hint">{t("voice.dispatchNote")}</div>
    </div>
  );
}
