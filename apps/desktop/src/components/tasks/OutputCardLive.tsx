import type { DesktopSettings } from "../../lib/settings";
import type { SessionPanelState } from "../../lib/session";
import { taskEffect, taskStateTone } from "../../lib/session";
import { Card, EmptyState, Notice, StatusPill } from "../ui";
import { useI18n } from "../../hooks/useI18n";

export function OutputCardLive({ settings, session }: { settings: DesktopSettings; session: SessionPanelState }) {
  const { t } = useI18n();
  const task = session.currentTask;
  const last = session.history[0] ?? null;
  const effect = taskEffect(task);
  const latestReceipt = task?.receipts[task.receipts.length - 1] ?? null;

  return (
    <Card
      title={t("output.title")}
      subtitle={t("output.liveSubtitle")}
      badge={
        <StatusPill tone={task ? taskStateTone(task.status) : last ? taskStateTone(last.status) : "neutral"}>
          {task ? task.status : last ? last.status : t("output.noResult")}
        </StatusPill>
      }
      testId="output-card"
    >
      {session.loading ? <Notice tone="info">{t("output.liveLoading")}</Notice> : null}
      {session.error ? <Notice tone="bad">{session.error}</Notice> : null}

      {task ? (
        <div className="gd-output-preview" data-testid="output-preview">
          <div className="gd-task-row-top">
            <div style={{ minWidth: 0 }}>
              <div className="gd-task-title">{task.taskId} · {task.summary}</div>
              <div className="gd-task-meta">
                {t("output.meta", {
                  mode: task.mode,
                  steps: task.steps.length,
                  total: task.stepsTotal,
                  receipts: task.receipts.length,
                })}
                {effect ? t("output.metaEffect", { effect }) : ""}
              </div>
            </div>
            <StatusPill tone={taskStateTone(task.status)}>{task.status}</StatusPill>
          </div>
          {task.pending ? (
            <Notice tone="warn">{t("output.waitingApproval", { name: task.pending.name })}</Notice>
          ) : null}
          {task.error ? (
            <Notice tone="bad">
              {task.error.code}: {task.error.message}
            </Notice>
          ) : null}
          {latestReceipt ? (
            <div className="gd-field-value" style={{ marginTop: 10 }}>
              <div className="gd-field-label">{t("output.latestReceipt")}</div>
              <div className="gd-field-content">
                <span className="gd-mono">{latestReceipt.stepId ?? "step"}</span> ·{" "}
                {t("task.stepEffect", { effect: latestReceipt.effect })}
                {latestReceipt.route ? ` · ${t("steps.route", { value: latestReceipt.route })}` : ""}
                {latestReceipt.errorCode ? ` · ${latestReceipt.errorCode}` : ""}
                {latestReceipt.hint ? ` · ${latestReceipt.hint}` : ""}
              </div>
            </div>
          ) : (
            <div className="gd-hint" style={{ marginTop: 8 }}>
              {t("output.noReceipt")}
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
        <EmptyState>{t("output.empty")}</EmptyState>
      )}

      <div className="gd-hint" style={{ marginTop: 10 }}>
        {t("output.fadeHint", { seconds: settings.outputSeconds })}
      </div>
    </Card>
  );
}
