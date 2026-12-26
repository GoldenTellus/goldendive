// Live session/task/output content rendered inside the dedicated panel windows.
// Only HUD, TaskBoard and Output panels use this; Draw/Point stay explicit
// placeholders until ink/point executors exist.

import { useSession } from "../../hooks/useSession";
import { useI18n } from "../../hooks/useI18n";
import type { PanelId } from "../../lib/panelWindows";
import { loadSettings } from "../../lib/settings";
import { getBrowserStorage } from "../../lib/storage";
import { Card, EmptyState, Notice, StatusPill } from "../ui";
import { SessionApprovalCard } from "../session/SessionApprovalCard";
import { SessionLiveSteps } from "../session/SessionLiveSteps";
import { SessionTaskDetail } from "../session/SessionTaskDetail";
import { LiveTaskBoardPanel } from "../tasks/LiveTaskBoardPanel";
import { OutputCardLive } from "../tasks/OutputCardLive";

export function PanelLiveBody({ panel }: { panel: PanelId }) {
  const session = useSession();
  const { t } = useI18n();

  if (panel === "taskboard") {
    return (
      <div className="gd-stack">
        <LiveTaskBoardPanel session={session} />
        {session.liveSteps.length > 0 ? <SessionLiveSteps steps={session.liveSteps} /> : null}
      </div>
    );
  }

  if (panel === "output") {
    const settings = loadSettings(getBrowserStorage());
    return <OutputCardLive settings={settings} session={session} />;
  }

  const task = session.currentTask;
  const last = session.history[0] ?? null;
  const pending = task?.pending ?? session.status.pendingApproval;
  return (
    <div className="gd-stack">
      {session.error ? <Notice tone="bad">{session.error}</Notice> : null}
      {!session.status.helperAvailable && !session.loading ? (
        <Notice tone="warn">
          {t("tasks.liveHelperUnavailable", {
            code: session.status.helper.code,
            detail: session.status.helper.detail,
          })}
        </Notice>
      ) : null}
      <Card
        title={t("session.title")}
        subtitle={t("session.subtitle")}
        badge={
          <StatusPill tone={task ? "info" : session.status.helperAvailable ? "ok" : "warn"}>
            {session.loading
              ? t("common.loading")
              : task
                ? task.status
                : session.status.helperAvailable
                  ? t("common.available")
                  : session.status.state}
          </StatusPill>
        }
        testId="panel-live-hud"
      >
        {task ? (
          <SessionTaskDetail task={task} />
        ) : last ? (
          <div className="gd-hint">
            <strong>{t("session.activeTask")}:</strong> {last.taskId} · {last.status}
          </div>
        ) : (
          <EmptyState>{t("session.noTask")}</EmptyState>
        )}
      </Card>
      {pending ? (
        <SessionApprovalCard
          pending={pending}
          onApprove={session.approve}
          busy={session.busy === "approving"}
        />
      ) : null}
      {session.liveSteps.length > 0 ? <SessionLiveSteps steps={session.liveSteps} /> : null}
    </div>
  );
}
