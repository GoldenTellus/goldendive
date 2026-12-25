import type { DesktopSettings } from "../../lib/settings";
import type { SessionPanelState } from "../../lib/session";
import { taskEffect, taskStateTone } from "../../lib/session";
import { Card, EmptyState, Notice, StatusPill } from "../ui";

export function OutputCardLive({ settings, session }: { settings: DesktopSettings; session: SessionPanelState }) {
  const task = session.currentTask;
  const last = session.history[0] ?? null;
  const effect = taskEffect(task);
  const latestReceipt = task?.receipts[task.receipts.length - 1] ?? null;

  return (
    <Card
      title="Output card"
      subtitle="Latest real session result; redacted by the session service. Timer/fade stream is not wired yet."
      badge={
        <StatusPill tone={task ? taskStateTone(task.status) : last ? taskStateTone(last.status) : "neutral"}>
          {task ? task.status : last ? last.status : "no result"}
        </StatusPill>
      }
      testId="output-card"
    >
      {session.loading ? <Notice tone="info">Loading session result…</Notice> : null}
      {session.error ? <Notice tone="bad">{session.error}</Notice> : null}

      {task ? (
        <div className="gd-output-preview" data-testid="output-preview">
          <div className="gd-task-row-top">
            <div style={{ minWidth: 0 }}>
              <div className="gd-task-title">{task.taskId} · {task.summary}</div>
              <div className="gd-task-meta">
                mode {task.mode} · steps {task.steps.length}/{task.stepsTotal} · receipts {task.receipts.length}
                {effect ? ` · effect ${effect}` : ""}
              </div>
            </div>
            <StatusPill tone={taskStateTone(task.status)}>{task.status}</StatusPill>
          </div>
          {task.pending ? (
            <Notice tone="warn">
              Waiting for approval ({task.pending.name}); no result has been produced yet.
            </Notice>
          ) : null}
          {task.error ? (
            <Notice tone="bad">
              {task.error.code}: {task.error.message}
            </Notice>
          ) : null}
          {latestReceipt ? (
            <div className="gd-field-value" style={{ marginTop: 10 }}>
              <div className="gd-field-label">Latest receipt</div>
              <div className="gd-field-content">
                <span className="gd-mono">{latestReceipt.stepId ?? "step"}</span> · effect {latestReceipt.effect}
                {latestReceipt.route ? ` · route ${latestReceipt.route}` : ""}
                {latestReceipt.errorCode ? ` · ${latestReceipt.errorCode}` : ""}
                {latestReceipt.hint ? ` · ${latestReceipt.hint}` : ""}
              </div>
            </div>
          ) : (
            <div className="gd-hint" style={{ marginTop: 8 }}>
              No receipt yet. Dry-run receipts are unverifiable and do not dispatch OS input.
            </div>
          )}
        </div>
      ) : last ? (
        <div className="gd-output-preview" data-testid="output-preview">
          <div className="gd-task-row-top">
            <div>
              <div className="gd-task-title">{last.taskId} · {last.summary}</div>
              <div className="gd-task-meta">
                mode {last.mode} · steps {last.stepCount}/{last.stepsTotal}
                {last.effect ? ` · effect ${last.effect}` : ""}
              </div>
            </div>
            <StatusPill tone={taskStateTone(last.status)}>{last.status}</StatusPill>
          </div>
          {last.errorCode ? (
            <Notice tone="bad">
              {last.errorCode}
              {last.errorMessage ? `: ${last.errorMessage}` : ""}
            </Notice>
          ) : null}
        </div>
      ) : (
        <EmptyState>No session output yet. Run a task from Session / Run; demo timers are preview-only.</EmptyState>
      )}

      <div className="gd-hint" style={{ marginTop: 10 }}>
        Configured fade duration: {settings.outputSeconds}s (settings only; hover/held/pinned timer demo is available in
        web preview). No ClockReport or live output stream is claimed.
      </div>
    </Card>
  );
}
