import { useState } from "react";
import { Button, Select, Switch } from "glisse";
import type { SessionPanelState, SessionMode, SubmitTaskInput } from "../../lib/session";
import {
  MOCK_SESSION_DETAIL,
  SESSION_LINE_EXAMPLES,
  SESSION_MODE_HINTS,
  SESSION_MODE_LABELS,
  SESSION_MODES,
  isSessionMode,
  sessionStateTone,
  validateSubmitInput,
} from "../../lib/session";
import { Card, EmptyState, FieldValue, Notice, Row, StatusPill } from "../ui";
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
      title="Session / Run"
      subtitle="In-process Tauri session service → gd-mcp ControlPlane / LiveRuntimeBackend → helper Unix socket"
      badge={
        <StatusPill tone={sessionStateTone(state.status.state)}>
          {state.loading ? "loading" : state.status.simulated ? "mock preview" : state.status.state}
        </StatusPill>
      }
      testId="session-run"
      className={className}
    >
      {preview ? (
        <Notice tone="warn">
          {MOCK_SESSION_DETAIL} Session controls are disabled; no task, approval or history is fabricated.
        </Notice>
      ) : state.loading ? (
        <Notice tone="info">Loading live session status from the Tauri backend…</Notice>
      ) : null}

      {state.error ? (
        <Notice tone="bad">
          Session error{state.errorStatus ? ` (${state.errorStatus})` : ""}
          {state.errorCode ? ` ${state.errorCode}` : ""}: {state.error}
        </Notice>
      ) : null}
      {!preview && !state.status.helperAvailable && state.status.state !== "ready" ? (
        <Notice tone="bad">
          Helper unavailable ({state.status.helper.code}){state.status.detail ? `: ${state.status.detail}` : ""}
        </Notice>
      ) : null}
      {localError ? <Notice tone="bad">{localError}</Notice> : null}

      <div className="gd-kv-grid" style={{ marginTop: 12 }}>
        <FieldValue
          label="Helper socket"
          value={
            <>
              <StatusPill tone={state.status.helper.available ? "ok" : "bad"}>
                {state.status.helper.available ? "available" : "unavailable"}
              </StatusPill>{" "}
              <span className="gd-mono">{state.status.helper.code || "unknown"}</span>
              {state.status.liveProbe ? <StatusPill tone="info">live probe</StatusPill> : null}
            </>
          }
        />
        <FieldValue label="Socket path" value={state.status.socketPath || "—"} />
        <FieldValue label="Mode / default" value={`${state.status.mode} / ${state.status.defaultMode}`} />
        <FieldValue
          label="Active task"
          value={
            state.status.activeTaskId
              ? `${state.status.activeTaskId} (${state.status.activeStatus ?? "running"})`
              : "idle"
          }
        />
        <FieldValue
          label="Queue / approval"
          value={`active ${state.status.queue.active}/${state.status.queue.maxConcurrent} · waiting approval ${state.status.queue.waitingApproval} · history ${state.status.historyCount}/${state.status.queue.historyLimit}`}
        />
        <FieldValue
          label="Pending approval"
          value={pending ? `${pending.name} (${pending.approvalId})` : "none"}
        />
      </div>
      <div className="gd-hint" style={{ marginTop: 6 }}>
        {state.status.queue.detail}
      </div>

      <div className="gd-session-form">
        <Row label="Instruction (safe line commands or a mock task)" hint="Deterministic line-DSL planner. Prose requires a configured provider + key; otherwise planner_unavailable (503).">
          <textarea
            className="gd-session-textarea"
            aria-label="Task instruction"
            rows={3}
            value={instruction}
            disabled={preview || busy}
            placeholder={'click 120 240\ntype "hello from goldendive"'}
            onChange={(event) => setInstruction(event.target.value)}
          />
        </Row>
        <div className="gd-hint">Examples: {SESSION_LINE_EXAMPLES.join(" · ")}</div>
        <Row label="Mode" hint={SESSION_MODE_HINTS[mode]}>
          <Select
            aria-label="Session mode"
            value={mode}
            disabled={preview || busy}
            items={SESSION_MODES.map((value) => ({ value, label: SESSION_MODE_LABELS[value] }))}
            onValueChange={(value) => {
              if (isSessionMode(value)) setMode(value);
            }}
          />
        </Row>
        <Row label="Target app" hint="Optional single app name sent in /agent/task apps (1–8 allowed).">
          <input
            className="gd-session-input"
            aria-label="Target app"
            value={app}
            disabled={preview || busy}
            placeholder="Safari"
            onChange={(event) => setApp(event.target.value)}
          />
        </Row>
        {mode === "drive" ? (
          <Row label="Explicit drive consent" hint="Required in addition to an Allow confirmation; drive never runs automatically.">
            <Switch
              aria-label="Explicit drive consent"
              checked={driveConsent}
              disabled={preview || busy}
              onCheckedChange={setDriveConsent}
            />
            <StatusPill tone={driveConsent ? "warn" : "neutral"}>
              {driveConsent ? "consent recorded (still needs Allow)" : "consent required"}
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
            Run task
          </Button>
          <Button
            variant="glass"
            data-testid="session-stop"
            disabled={preview || busy || !canStop}
            loading={state.busy === "stopping"}
            onClick={() => void onStop(activeTaskId ?? undefined)}
          >
            Stop
          </Button>
          <StatusPill tone="neutral">dry-run default</StatusPill>
          <StatusPill tone="neutral">no CLI spawn</StatusPill>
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
        <EmptyState>
          {preview
            ? "Session preview: no real task exists in web preview."
            : "No session task yet. Dry-run is the default and never dispatches OS input."}
        </EmptyState>
      )}

      <div style={{ marginTop: 12 }} data-testid="session-history">
        <div className="gd-task-row-top">
          <div className="gd-field-label">Recent session history</div>
          <StatusPill tone="neutral">
            {state.history.length}/{state.historyLimit} · in-memory
          </StatusPill>
        </div>
        {state.history.length === 0 ? (
          <div className="gd-hint">No tasks recorded in this desktop process yet.</div>
        ) : (
          <ul className="gd-list" style={{ marginTop: 6 }}>
            {state.history.map((entry) => (
              <li key={entry.taskId} className="gd-list-item">
                <span className="gd-mono">{entry.taskId}</span> · {entry.mode} · {entry.status} · {entry.summary}
                {entry.effect ? <> · effect {entry.effect}</> : null}
                {entry.errorCode ? <> · {entry.errorCode}</> : null}
                {entry.errorMessage ? <>: {entry.errorMessage}</> : null}
              </li>
            ))}
          </ul>
        )}
        <div className="gd-hint" style={{ marginTop: 6 }}>
          Bounded local history ({state.historyLimit}); no raw instruction or typed text is stored; cleared on app exit.
        </div>
      </div>
    </Card>
  );
}
