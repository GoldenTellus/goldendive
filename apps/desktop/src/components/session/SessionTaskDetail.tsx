import type { SessionTask } from "../../lib/session";
import { taskEffect, taskStateTone } from "../../lib/session";
import { EmptyState, Notice, StatusPill } from "../ui";

function effectTone(effect: string | null): "ok" | "warn" | "bad" | "neutral" {
  if (effect === "confirmed") return "ok";
  if (effect === "refused") return "bad";
  if (effect === "partial" || effect === "suspected_noop") return "warn";
  return "neutral";
}

export function SessionTaskDetail({ task }: { task: SessionTask }) {
  const effect = taskEffect(task);
  return (
    <div className="gd-preview-card" style={{ marginTop: 12 }} data-testid="session-task-detail">
      <div className="gd-task-row-top">
        <div style={{ minWidth: 0 }}>
          <div className="gd-task-title">
            {task.taskId} · {task.summary}
          </div>
          <div className="gd-task-meta">
            mode {task.mode} · apps {task.apps.length > 0 ? task.apps.join(", ") : "—"} · max {task.maxTurns} turns /{" "}
            {task.maxSeconds}s · approval {task.approve} · {task.stepsTotal} step(s)
          </div>
        </div>
        <div className="gd-button-row">
          {task.simulated ? <StatusPill tone="warn">simulated</StatusPill> : null}
          <StatusPill tone={taskStateTone(task.status)}>{task.status}</StatusPill>
        </div>
      </div>

      {effect ? (
        <div className="gd-button-row" style={{ marginTop: 8 }}>
          <StatusPill tone={effectTone(effect)}>effect {effect}</StatusPill>
          {task.receipts.length > 0 ? (
            <StatusPill tone="neutral">{task.receipts.length} receipt(s)</StatusPill>
          ) : null}
        </div>
      ) : null}

      {task.error ? (
        <Notice tone="bad">
          {task.error.code}: {task.error.message}
        </Notice>
      ) : null}

      {task.pending ? (
        <Notice tone="warn">
          Waiting for approval: {task.pending.name} ({task.pending.reason || "confirmation required"}). No step runs until
          Allow.
        </Notice>
      ) : null}

      <div style={{ marginTop: 10 }}>
        <div className="gd-field-label">Steps (last 30 retained)</div>
        {task.steps.length === 0 ? (
          <EmptyState>No steps recorded yet.</EmptyState>
        ) : (
          <ul className="gd-list" style={{ marginTop: 5 }}>
            {task.steps.map((step) => (
              <li key={`${task.taskId}-step-${step.step}`} className="gd-list-item">
                <span className="gd-mono">#{step.step}</span> <strong>{step.tool}</strong>
                {step.app ? <> · app {step.app}</> : null}
                {step.effect ? <> · effect {step.effect}</> : null}
                {step.note ? <> · {step.note}</> : null}
              </li>
            ))}
          </ul>
        )}
      </div>

      <div style={{ marginTop: 10 }}>
        <div className="gd-field-label">Receipts (redacted)</div>
        {task.receipts.length === 0 ? (
          <div className="gd-hint">No receipts yet. Dry-run emits dry-run/unverifiable receipts without helper dispatch.</div>
        ) : (
          <ul className="gd-list" style={{ marginTop: 5 }}>
            {task.receipts.map((receipt, index) => (
              <li key={`${task.taskId}-receipt-${index}`} className="gd-list-item">
                <StatusPill tone={receipt.ok ? "ok" : "bad"}>{receipt.ok ? "ok" : "refused"}</StatusPill>{" "}
                <span className="gd-mono">{receipt.stepId ?? `#${index + 1}`}</span> · effect {receipt.effect}
                {receipt.route ? <> · route {receipt.route}</> : null}
                {receipt.errorCode ? <> · {receipt.errorCode}</> : null}
                {receipt.hint ? <> · {receipt.hint}</> : null}
                {receipt.evidence ? <> · {receipt.evidence}</> : null}
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}
