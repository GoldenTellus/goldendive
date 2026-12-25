import { useMemo, useState } from "react";
import { SearchField } from "glisse";
import type { SessionHistoryEntry, SessionPanelState } from "../../lib/session";
import { historyEntryTone } from "../../lib/session";
import { Card, EmptyState, Notice, StatusPill } from "../ui";
import { useI18n } from "../../hooks/useI18n";

function formatTime(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) return "—";
  return new Date(ms).toLocaleString([], { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
}

function matchesQuery(entry: SessionHistoryEntry, query: string): boolean {
  const needle = query.trim().toLowerCase();
  if (!needle) return true;
  return [
    entry.taskId,
    entry.summary,
    entry.mode,
    entry.status,
    entry.effect ?? "",
    entry.errorCode ?? "",
    entry.errorMessage ?? "",
    entry.apps.join(" "),
  ].some((value) => value.toLowerCase().includes(needle));
}

export function HistoryLive({ session }: { session: SessionPanelState }) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");
  const entries = useMemo(
    () => session.history.filter((entry) => matchesQuery(entry, query)),
    [session.history, query],
  );

  return (
    <div className="gd-grid">
      <div className="gd-grid-wide">
        <Card
          title={t("history.title")}
          subtitle={t("history.liveSubtitle")}
          badge={
            <StatusPill tone={session.status.helperAvailable ? "info" : "warn"}>
              {session.loading
                ? t("common.loading")
                : session.status.helperAvailable
                  ? t("history.liveBadge")
                  : t("common.unavailable")}
            </StatusPill>
          }
          testId="history-screen"
        >
          {session.loading ? <Notice tone="info">{t("history.loading")}</Notice> : null}
          {session.error ? <Notice tone="bad">{session.error}</Notice> : null}
          {!session.status.helperAvailable ? (
            <Notice tone="warn">
              {t("history.helperUnavailable", { code: session.status.helper.code })}
            </Notice>
          ) : null}
          <div className="gd-toolbar-row" style={{ marginTop: 12 }}>
            <div style={{ flex: "1 1 280px", maxWidth: 440 }}>
              <SearchField
                aria-label={t("history.liveSearchAria")}
                placeholder={t("history.livePlaceholder")}
                value={query}
                onValueChange={setQuery}
              />
            </div>
            <StatusPill tone="neutral">
              {t("history.liveCount", {
                shown: entries.length,
                total: session.history.length,
                limit: session.historyLimit,
              })}
            </StatusPill>
          </div>
          <div className="gd-hint" style={{ marginBottom: 12 }}>
            {t("history.liveHint")}
          </div>

          {entries.length === 0 ? (
            <EmptyState>
              {session.history.length === 0 ? t("history.liveEmpty") : t("history.liveNoMatch")}
            </EmptyState>
          ) : (
            <div className="gd-task-list" data-testid="history-live-list">
              {entries.map((entry) => (
                <div key={entry.taskId} className="gd-task-row" role="listitem">
                  <div className="gd-task-row-top">
                    <div style={{ minWidth: 0 }}>
                      <div className="gd-task-title">
                        {entry.taskId} · {entry.summary}
                      </div>
                      <div className="gd-task-meta">
                        {entry.mode} · apps {entry.apps.length > 0 ? entry.apps.join(", ") : "—"} · steps{" "}
                        {entry.stepCount}/{entry.stepsTotal} · {formatTime(entry.updatedAtMs)}
                      </div>
                    </div>
                    <StatusPill tone={historyEntryTone(entry)}>{entry.status}</StatusPill>
                  </div>
                  <div className="gd-button-row" style={{ marginTop: 6 }}>
                    {entry.effect ? (
                      <StatusPill tone="neutral">{t("task.effect", { effect: entry.effect })}</StatusPill>
                    ) : null}
                    {entry.errorCode ? (
                      <StatusPill tone="bad">
                        {entry.errorCode}
                        {entry.errorMessage ? `: ${entry.errorMessage}` : ""}
                      </StatusPill>
                    ) : null}
                  </div>
                </div>
              ))}
            </div>
          )}

          <div className="gd-notice" style={{ marginTop: 12 }}>
            {t("history.liveNotice", { limit: session.historyLimit })}
          </div>
        </Card>
      </div>
    </div>
  );
}
