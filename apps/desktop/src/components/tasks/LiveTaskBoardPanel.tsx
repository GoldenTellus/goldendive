import type { SessionPanelState, SessionTaskStatus } from "../../lib/session";
import { taskStateTone } from "../../lib/session";
import { Card, EmptyState, Notice, StatusPill } from "../ui";
import { SessionTaskDetail } from "../session/SessionTaskDetail";
import { useI18n } from "../../hooks/useI18n";

interface LiveRow {
  taskId: string;
  status: SessionTaskStatus;
  mode: string;
  apps: string[];
  summary: string;
  steps: string;
  effect: string | null;
  error: string | null;
}

const LIVE_ROW_CAP = 4;

function rowsFrom(session: SessionPanelState): LiveRow[] {
  const rows: LiveRow[] = [];
  const current = session.currentTask;
  if (current) {
    rows.push({
      taskId: current.taskId,
      status: current.status,
      mode: current.mode,
      apps: current.apps,
      summary: current.summary,
      steps: `${current.steps.length}/${current.stepsTotal}`,
      effect: typeof current.result === "object" && current.result !== null
        ? String((current.result as { effect?: unknown }).effect ?? "")
        : null,
      error: current.error ? `${current.error.code}: ${current.error.message}` : null,
    });
  }
  for (const entry of session.history) {
    if (rows.some((row) => row.taskId === entry.taskId)) continue;
    rows.push({
      taskId: entry.taskId,
      status: entry.status,
      mode: entry.mode,
      apps: entry.apps,
      summary: entry.summary,
      steps: `${entry.stepCount}/${entry.stepsTotal}`,
      effect: entry.effect,
      error: entry.errorCode ? `${entry.errorCode}${entry.errorMessage ? `: ${entry.errorMessage}` : ""}` : null,
    });
  }
  return rows;
}

export function LiveTaskBoardPanel({ session }: { session: SessionPanelState }) {
  const { t } = useI18n();
  const rows = rowsFrom(session);
  const visible = rows.slice(0, LIVE_ROW_CAP);
  const overflow = Math.max(0, rows.length - LIVE_ROW_CAP);
  const helperDetail = session.status.helper.detail;

  return (
    <Card
      title={t("tasks.boardTitle")}
      subtitle={t("tasks.liveSubtitle")}
      badge={
        <StatusPill tone={session.status.helperAvailable ? "info" : "warn"}>
          {session.loading
            ? t("common.loading")
            : session.status.helperAvailable
              ? t("tasks.liveBadge")
              : session.status.state}
        </StatusPill>
      }
      testId="task-board"
    >
      {session.loading ? <Notice tone="info">{t("tasks.liveLoading")}</Notice> : null}
      {session.error ? <Notice tone="bad">{session.error}</Notice> : null}
      {!session.status.helperAvailable ? (
        <Notice tone="warn">
          {t("tasks.liveHelperUnavailable", { code: session.status.helper.code, detail: helperDetail })}
        </Notice>
      ) : null}

      {visible.length === 0 ? (
        <EmptyState>{t("tasks.liveEmpty")}</EmptyState>
      ) : (
        <div className="gd-task-list" role="list" aria-label={t("tasks.liveAria")}>
          {visible.map((row) => (
            <div key={row.taskId} className="gd-task-row" role="listitem">
              <div className="gd-task-row-top">
                <div style={{ minWidth: 0 }}>
                  <div className="gd-task-title">{row.taskId}</div>
                  <div className="gd-task-meta">
                    {row.mode} · apps {row.apps.length > 0 ? row.apps.join(", ") : "—"} · steps {row.steps} · {row.summary}
                  </div>
                </div>
                <StatusPill tone={taskStateTone(row.status)}>{row.status}</StatusPill>
              </div>
              <div className="gd-button-row" style={{ marginTop: 6 }}>
                {row.effect ? <StatusPill tone="neutral">{t("task.effect", { effect: row.effect })}</StatusPill> : null}
                {row.error ? <StatusPill tone="bad">{row.error}</StatusPill> : null}
              </div>
            </div>
          ))}
          {overflow > 0 ? <StatusPill tone="warn">{t("tasks.liveMore", { count: overflow })}</StatusPill> : null}
        </div>
      )}

      {session.currentTask ? <SessionTaskDetail task={session.currentTask} /> : null}
      <Notice tone="info">{t("tasks.liveNotice")}</Notice>
    </Card>
  );
}
