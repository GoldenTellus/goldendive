import type { SessionTask } from "../../lib/session";
import { taskEffect, taskStateTone } from "../../lib/session";
import { EmptyState, Notice, StatusPill } from "../ui";
import { useI18n } from "../../hooks/useI18n";

function effectTone(effect: string | null): "ok" | "warn" | "bad" | "neutral" {
  if (effect === "confirmed") return "ok";
  if (effect === "refused") return "bad";
  if (effect === "partial" || effect === "suspected_noop") return "warn";
  return "neutral";
}

export function SessionTaskDetail({ task }: { task: SessionTask }) {
  const { t } = useI18n();
  const effect = taskEffect(task);
  return (
    <div className="gd-preview-card" style={{ marginTop: 12 }} data-testid="session-task-detail">
      <div className="gd-task-row-top">
        <div style={{ minWidth: 0 }}>
          <div className="gd-task-title">
            {task.taskId} · {task.summary}
          </div>
          <div className="gd-task-meta">
            {t("task.meta", {
              mode: task.mode,
              apps: task.apps.length > 0 ? task.apps.join(", ") : "—",
              turns: task.maxTurns,
              seconds: task.maxSeconds,
              approve: task.approve,
              steps: task.stepsTotal,
            })}
          </div>
        </div>
        <div className="gd-button-row">
          {task.simulated ? <StatusPill tone="warn">{t("task.simulated")}</StatusPill> : null}
          <StatusPill tone={taskStateTone(task.status)}>{task.status}</StatusPill>
        </div>
      </div>

      {effect ? (
        <div className="gd-button-row" style={{ marginTop: 8 }}>
          <StatusPill tone={effectTone(effect)}>{t("task.effect", { effect })}</StatusPill>
          {task.receipts.length > 0 ? (
            <StatusPill tone="neutral">{t("task.receiptsCount", { count: task.receipts.length })}</StatusPill>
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
          {t("task.waitingApproval", {
            name: task.pending.name,
            reason: task.pending.reason || t("task.confirmationRequired"),
          })}
        </Notice>
      ) : null}

      <div style={{ marginTop: 10 }}>
        <div className="gd-field-label">{t("task.steps")}</div>
        {task.steps.length === 0 ? (
          <EmptyState>{t("task.noSteps")}</EmptyState>
        ) : (
          <ul className="gd-list" style={{ marginTop: 5 }}>
            {task.steps.map((step) => (
              <li key={`${task.taskId}-step-${step.step}`} className="gd-list-item">
                <span className="gd-mono">#{step.step}</span> <strong>{step.tool}</strong>
                {step.app ? <> · {t("task.stepApp", { app: step.app })}</> : null}
                {step.effect ? <> · {t("task.stepEffect", { effect: step.effect })}</> : null}
                {step.note ? <> · {step.note}</> : null}
              </li>
            ))}
          </ul>
        )}
      </div>

      <div style={{ marginTop: 10 }}>
        <div className="gd-field-label">{t("task.receipts")}</div>
        {task.receipts.length === 0 ? (
          <div className="gd-hint">{t("task.noReceipts")}</div>
        ) : (
          <ul className="gd-list" style={{ marginTop: 5 }}>
            {task.receipts.map((receipt, index) => (
              <li key={`${task.taskId}-receipt-${index}`} className="gd-list-item">
                <StatusPill tone={receipt.ok ? "ok" : "bad"}>{receipt.ok ? "ok" : "refused"}</StatusPill>{" "}
                <span className="gd-mono">{receipt.stepId ?? `#${index + 1}`}</span> ·{" "}
                {t("task.stepEffect", { effect: receipt.effect })}
                {receipt.route ? <> · {t("steps.route", { value: receipt.route })}</> : null}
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
