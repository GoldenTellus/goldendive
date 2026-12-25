import { useState } from "react";
import { Button } from "glisse";
import type { SessionPanelState } from "../../lib/session";
import { LiveTaskBoardPanel } from "./LiveTaskBoardPanel";
import { Card, DemoBanner, EmptyState, Notice, StatusPill } from "../ui";
import {
  SIX_CLOCK_DISPLAY_LOCATIONS,
  SIX_CLOCK_KEYS,
  clockSegments,
  clockValues,
  formatMs,
  totalClockMs,
} from "../../lib/clocks";
import {
  TASK_BOARD_COMPLETE_AFTER_MS,
  TASK_BOARD_MAX_VISIBLE,
  TASK_BOARD_REMOVE_AFTER_MS,
  boardView,
  seedDemoTasks,
  tickTaskBoard,
  type TaskBoardState,
} from "../../lib/taskBoard";
import { useI18n } from "../../hooks/useI18n";

export function TaskBoardPanel({ session }: { session?: SessionPanelState }) {
  if (session?.source === "tauri") return <LiveTaskBoardPanel session={session} />;
  return <DemoTaskBoardPanel />;
}

function DemoTaskBoardPanel() {
  const { t } = useI18n();
  const [baseNow] = useState(() => Date.now());
  const [offsetMs, setOffsetMs] = useState(0);
  const [state, setState] = useState<TaskBoardState>(() => seedDemoTasks(baseNow));
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const now = baseNow + offsetMs;
  const view = boardView(state, now);
  const selected = view.visible.find((row) => row.id === selectedId) ?? view.visible[0] ?? null;

  function advance(ms: number) {
    const nextOffset = offsetMs + ms;
    const nextNow = baseNow + nextOffset;
    setOffsetMs(nextOffset);
    setState((prev) => tickTaskBoard(prev, nextNow));
  }

  function reset() {
    setOffsetMs(0);
    setState(seedDemoTasks(baseNow));
    setSelectedId(null);
  }

  return (
    <Card
      title={t("tasks.boardTitle")}
      subtitle={t("tasks.boardSubtitle", {
        maxRows: TASK_BOARD_MAX_VISIBLE,
        complete: TASK_BOARD_COMPLETE_AFTER_MS / 1000,
        remove: TASK_BOARD_REMOVE_AFTER_MS / 1000,
      })}
      badge={<StatusPill tone="info">{t("history.demoBadge")}</StatusPill>}
      testId="task-board"
    >
      <DemoBanner>{t("tasks.demoBanner")}</DemoBanner>
      <div className="gd-toolbar-row" style={{ marginTop: 12 }}>
        <Button size="sm" variant="glass" onClick={() => advance(1000)}>
          {t("tasks.advance1")}
        </Button>
        <Button size="sm" variant="glass" onClick={() => advance(5000)}>
          {t("tasks.advance5")}
        </Button>
        <Button size="sm" variant="glass" onClick={() => advance(20_000)}>
          {t("tasks.advance20")}
        </Button>
        <Button size="sm" variant="glass" onClick={reset}>
          {t("tasks.resetDemo")}
        </Button>
        <StatusPill tone="neutral">{t("tasks.simulated", { seconds: Math.round(offsetMs / 1000) })}</StatusPill>
        {view.overflowCount > 0 ? (
          <StatusPill tone="warn" title="Additional tasks beyond the 4-row cap">
            {t("tasks.overflow", { count: view.overflowCount })}
          </StatusPill>
        ) : null}
      </div>

      {view.visible.length === 0 ? (
        <EmptyState>{t("tasks.empty")}</EmptyState>
      ) : (
        <div className="gd-task-list" role="list" aria-label={t("tasks.rowsAria")}>
          {view.visible.map((row) => {
            const clocks = clockValues(row.clocks);
            const idleFor = Math.max(0, now - row.lastStepAtMs);
            return (
              <button
                key={row.id}
                type="button"
                className="gd-task-row"
                role="listitem"
                aria-pressed={selected?.id === row.id}
                onClick={() => setSelectedId(row.id)}
              >
                <div className="gd-task-row-top">
                  <div style={{ minWidth: 0 }}>
                    <div className="gd-task-title">{row.title}</div>
                    <div className="gd-task-meta">
                      {row.app} · {row.stepCount} steps · last step {formatMs(idleFor)} ago · status {row.status}
                    </div>
                  </div>
                  <StatusPill tone={row.status === "active" ? "info" : "ok"}>{row.status}</StatusPill>
                </div>
                <div className="gd-clock-strip" aria-label={t("tasks.sixClocksAria", { title: row.title })}>
                  {SIX_CLOCK_KEYS.map((key) => (
                    <span key={key}>
                      {key} <strong>{formatMs(clocks[key])}</strong>
                    </span>
                  ))}
                </div>
              </button>
            );
          })}
        </div>
      )}

      {selected ? (
        <div className="gd-preview-card" style={{ marginTop: 12 }} data-testid="task-detail">
          <div className="gd-task-row-top">
            <div>
              <div className="gd-task-title">{selected.title}</div>
              <div className="gd-task-meta">
                {t("tasks.detailMeta", {
                  app: selected.app,
                  total: formatMs(totalClockMs(selected.clocks)),
                })}
              </div>
            </div>
            <StatusPill tone={selected.completedAtMs !== null ? "ok" : "info"}>{selected.status}</StatusPill>
          </div>
          <div className="gd-clock-grid" style={{ marginTop: 10 }}>
            {clockSegments(selected.clocks).map((segment) => (
              <div
                key={segment.key}
                className={`gd-clock-cell ${segment.kind === "split" ? "gd-clock-cell-split" : ""}`}
                data-clock={segment.key}
              >
                <div className="gd-clock-label">{segment.label}</div>
                <div className="gd-clock-value">{formatMs(segment.valueMs)}</div>
              </div>
            ))}
          </div>
          <div className="gd-hint" style={{ marginTop: 8 }}>
            totalMs = see + send + think + act + app + check. <span className="gd-mono">act-waiting</span> and{" "}
            <span className="gd-mono">waiting</span> are split-out display columns; they are not added again to totalMs.
          </div>
        </div>
      ) : null}

      <Notice tone="info">
        {t("tasks.displayLocations", { locations: SIX_CLOCK_DISPLAY_LOCATIONS.join("; ") })}
      </Notice>
    </Card>
  );
}
