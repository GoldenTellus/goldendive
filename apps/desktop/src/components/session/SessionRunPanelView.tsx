import { useState } from "react";
import { Button, Select, Switch } from "glisse";
import type { SessionPanelState, SessionMode, SubmitTaskInput } from "../../lib/session";
import {
  MOCK_SESSION_DETAIL,
  SESSION_LINE_EXAMPLES,
  SESSION_MODES,
  isSessionMode,
  sessionStateTone,
  validateSubmitInput,
} from "../../lib/session";
import { Card, EmptyState, FieldValue, Notice, Row, StatusPill } from "../ui";
import { useI18n } from "../../hooks/useI18n";
import type { MessageKey } from "../../lib/i18n";

const SESSION_MODE_LABEL_KEYS: Record<SessionMode, MessageKey> = {
  "dry-run": "session.mode.dryRun",
  background: "session.mode.background",
  drive: "session.mode.drive",
};

const SESSION_MODE_HINT_KEYS: Record<SessionMode, MessageKey> = {
  "dry-run": "session.modeHint.dryRun",
  background: "session.modeHint.background",
  drive: "session.modeHint.drive",
};
import { SessionApprovalCard } from "./SessionApprovalCard";
import { SessionLiveSteps } from "./SessionLiveSteps";
import { SessionTaskDetail } from "./SessionTaskDetail";

export interface SessionRunPanelViewProps {
  state: SessionPanelState;
  onSubmit: (input: SubmitTaskInput) => unknown;
  onApprove: (approvalId: string, approved: boolean) => unknown;
  onStop: (taskId?: string) => unknown;
  className?: string;
}

export function SessionRunPanelView({ state, onSubmit, onApprove, onStop, className }: SessionRunPanelViewProps) {
  const { t } = useI18n();
  const [instruction, setInstruction] = useState("");
  const [mode, setMode] = useState<SessionMode>(state.status.defaultMode ?? "dry-run");
  const [driveConsent, setDriveConsent] = useState(false);
  const [app, setApp] = useState("Safari");
  const [localError, setLocalError] = useState<string | null>(null);

  const preview = state.source !== "tauri";
  const busy = state.busy !== "idle";
  const pending = state.currentTask?.pending ?? state.status.pendingApproval;
  const activeTaskId = state.currentTask?.taskId ?? state.status.activeTaskId;
  const canStop = state.currentTask?.status === "running" || pending !== null || state.status.activeTaskId !== null;

  function submit() {
    const input: SubmitTaskInput = {
      instruction,
      apps: app.trim() ? [app.trim()] : undefined,
      mode,
      approve: "acts",
      driveConsent: mode === "drive" ? driveConsent : undefined,
    };
    const invalid = validateSubmitInput(input);
    if (invalid) {
      setLocalError(invalid);
      return;
    }
    setLocalError(null);
    void onSubmit(input);
  }

  return (
    <Card
      title={t("session.title")}
      subtitle={t("session.subtitle")}
      badge={
        <StatusPill tone={sessionStateTone(state.status.state)}>
          {state.loading ? t("common.loading") : state.status.simulated ? t("common.mockPreview") : state.status.state}
        </StatusPill>
      }
      testId="session-run"
      className={className}
    >
      {preview ? (
        <Notice tone="warn">
          {MOCK_SESSION_DETAIL}
          {t("session.mockControls")}
        </Notice>
      ) : state.loading ? (
        <Notice tone="info">{t("session.loading")}</Notice>
      ) : null}

      {state.error ? (
        <Notice tone="bad">
          {t("session.error")}
          {state.errorStatus ? ` (${state.errorStatus})` : ""}
          {state.errorCode ? ` ${state.errorCode}` : ""}: {state.error}
        </Notice>
      ) : null}
      {!preview && !state.status.helperAvailable && state.status.state !== "ready" ? (
        <Notice tone="bad">
          {t("session.helperUnavailable")} ({state.status.helper.code})
          {state.status.detail ? `: ${state.status.detail}` : ""}
        </Notice>
      ) : null}
      {localError ? <Notice tone="bad">{localError}</Notice> : null}

      <div className="gd-kv-grid" style={{ marginTop: 12 }}>
        <FieldValue
          label={t("session.helperSocket")}
          value={
            <>
              <StatusPill tone={state.status.helper.available ? "ok" : "bad"}>
                {state.status.helper.available ? t("common.available") : t("common.unavailable")}
              </StatusPill>{" "}
              <span className="gd-mono">{state.status.helper.code || "unknown"}</span>
              {state.status.liveProbe ? <StatusPill tone="info">{t("common.liveProbe")}</StatusPill> : null}
            </>
          }
        />
        <FieldValue label={t("session.socketPath")} value={state.status.socketPath || "—"} />
        <FieldValue label={t("session.modeDefault")} value={`${state.status.mode} / ${state.status.defaultMode}`} />
        <FieldValue
          label={t("session.activeTask")}
          value={
            state.status.activeTaskId
              ? `${state.status.activeTaskId} (${state.status.activeStatus ?? "running"})`
              : "idle"
          }
        />
        <FieldValue
          label={t("session.queueApproval")}
          value={t("session.queueLine", {
            active: state.status.queue.active,
            max: state.status.queue.maxConcurrent,
            waiting: state.status.queue.waitingApproval,
            history: state.status.historyCount,
            limit: state.status.queue.historyLimit,
          })}
        />
        <FieldValue
          label={t("session.pendingApproval")}
          value={pending ? `${pending.name} (${pending.approvalId})` : t("common.none")}
        />
      </div>
      <div className="gd-hint" style={{ marginTop: 6 }}>
        {state.status.queue.detail}
      </div>

      <div className="gd-session-form">
        <Row label={t("session.instruction")} hint="Deterministic line-DSL planner. Prose requires a configured provider + key; otherwise planner_unavailable (503).">
          <textarea
            className="gd-session-textarea"
            aria-label={t("session.instructionAria")}
            rows={3}
            value={instruction}
            disabled={preview || busy}
            placeholder={'click 120 240\ntype "hello from goldendive"'}
            onChange={(event) => setInstruction(event.target.value)}
          />
        </Row>
        <div className="gd-hint">{t("session.examples", { examples: SESSION_LINE_EXAMPLES.join(" · ") })}</div>
        <Row label={t("session.mode")} hint={t(SESSION_MODE_HINT_KEYS[mode])}>
          <Select
            aria-label="Session mode"
            value={mode}
            disabled={preview || busy}
            items={SESSION_MODES.map((value) => ({ value, label: t(SESSION_MODE_LABEL_KEYS[value]) }))}
            onValueChange={(value) => {
              if (isSessionMode(value)) setMode(value);
            }}
          />
        </Row>
        <Row label={t("session.targetApp")} hint="Optional single app name sent in /agent/task apps (1–8 allowed).">
          <input
            className="gd-session-input"
            aria-label={t("session.targetAria")}
            value={app}
            disabled={preview || busy}
            placeholder="Safari"
            onChange={(event) => setApp(event.target.value)}
          />
        </Row>
        {mode === "drive" ? (
          <Row label={t("session.driveConsent")} hint="Required in addition to an Allow confirmation; drive never runs automatically.">
            <Switch
              aria-label={t("session.driveAria")}
              checked={driveConsent}
              disabled={preview || busy}
              onCheckedChange={setDriveConsent}
            />
            <StatusPill tone={driveConsent ? "warn" : "neutral"}>
              {driveConsent ? t("session.driveRecorded") : t("session.driveRequired")}
            </StatusPill>
          </Row>
        ) : null}
        <div className="gd-button-row">
          <Button
            variant="filled"
            data-testid="session-submit"
            disabled={preview || state.loading || busy}
            loading={state.busy === "submitting"}
            onClick={submit}
          >
            {t("session.run")}
          </Button>
          <Button
            variant="glass"
            data-testid="session-stop"
            disabled={preview || busy || !canStop}
            loading={state.busy === "stopping"}
            onClick={() => void onStop(activeTaskId ?? undefined)}
          >
            {t("session.stop")}
          </Button>
          <StatusPill tone="neutral">{t("session.dryDefault")}</StatusPill>
          <StatusPill tone="neutral">{t("session.noCliSpawn")}</StatusPill>
        </div>
      </div>

      {pending ? (
        <SessionApprovalCard
          pending={pending}
          disabled={preview}
          busy={state.busy === "approving"}
          onApprove={(approvalId, approved) => void onApprove(approvalId, approved)}
        />
      ) : null}

      {state.liveSteps.length > 0 ? <SessionLiveSteps steps={state.liveSteps} /> : null}

      {state.currentTask ? (
        <SessionTaskDetail task={state.currentTask} />
      ) : (
        <EmptyState>{preview ? t("session.previewEmpty") : t("session.noTask")}</EmptyState>
      )}

      <div style={{ marginTop: 12 }} data-testid="session-history">
        <div className="gd-task-row-top">
          <div className="gd-field-label">{t("session.history")}</div>
          <StatusPill tone="neutral">
            {t("session.historyMeta", { count: state.history.length, limit: state.historyLimit })}
          </StatusPill>
        </div>
        {state.history.length === 0 ? (
          <div className="gd-hint">{t("session.historyEmpty")}</div>
        ) : (
          <ul className="gd-list" style={{ marginTop: 6 }}>
            {state.history.map((entry) => (
              <li key={entry.taskId} className="gd-list-item">
                <span className="gd-mono">{entry.taskId}</span> · {entry.mode} · {entry.status} · {entry.summary}
                {entry.effect ? <> · {t("task.stepEffect", { effect: entry.effect })}</> : null}
                {entry.errorCode ? <> · {entry.errorCode}</> : null}
                {entry.errorMessage ? <>: {entry.errorMessage}</> : null}
              </li>
            ))}
          </ul>
        )}
        <div className="gd-hint" style={{ marginTop: 6 }}>
          {t("session.historyHint", { limit: state.historyLimit })}
        </div>
      </div>
    </Card>
  );
}
