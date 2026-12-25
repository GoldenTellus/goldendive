import { useEffect, useMemo, useRef, useState } from "react";
import type { KeyboardEvent as ReactKeyboardEvent } from "react";
import { Button, SearchField } from "glisse";
import { Card, DemoBanner, EmptyState, Notice, StatusPill } from "../components/ui";
import {
  HISTORY_COPY_FEEDBACK_MS,
  failedStepSummary,
  flattenGroups,
  groupHistory,
  isCopyFeedbackActive,
  moveSelection,
  searchHistory,
  type HistoryEntry,
} from "../lib/history";
import { seedDemoHistory } from "../lib/demoData";
import type { SessionPanelState } from "../lib/session";
import { useSession } from "../hooks/useSession";
import { HistoryLive } from "../components/history/HistoryLive";

const GROUP_TITLES = [
  ["today", "Today"],
  ["yesterday", "Yesterday"],
  ["earlier", "Earlier"],
] as const;

function formatTime(ms: number): string {
  const date = new Date(ms);
  return date.toLocaleString([], { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
}

export function HistoryScreen({ session: override }: { session?: SessionPanelState } = {}) {
  const live = useSession();
  const session = override ?? live;
  if (session.source === "tauri") return <HistoryLive session={session} />;
  return <HistoryDemo />;
}

function HistoryDemo() {
  const [nowMs] = useState(() => Date.now());
  const [entries] = useState<HistoryEntry[]>(() => seedDemoHistory(nowMs));
  const [query, setQuery] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [copiedAt, setCopiedAt] = useState<number | null>(null);
  const [copyError, setCopyError] = useState<string | null>(null);
  const copyTimer = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (copyTimer.current !== null) window.clearTimeout(copyTimer.current);
    };
  }, []);

  const filtered = useMemo(() => searchHistory(entries, query), [entries, query]);
  const groups = useMemo(() => groupHistory(filtered, nowMs), [filtered, nowMs]);
  const flat = useMemo(() => flattenGroups(groups), [groups]);
  const safeIndex = flat.length === 0 ? -1 : Math.min(Math.max(selectedIndex, 0), flat.length - 1);
  const selected = safeIndex >= 0 ? flat[safeIndex] : null;

  function handleKeyDown(event: ReactKeyboardEvent<HTMLDivElement>) {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    event.preventDefault();
    const direction = event.key === "ArrowDown" ? "down" : "up";
    const next = moveSelection(flat.length, safeIndex, direction);
    setSelectedIndex(next);
  }

  async function copyResult(entry: HistoryEntry) {
    setCopyError(null);
    try {
      if (typeof navigator === "undefined" || !navigator.clipboard?.writeText) {
        setCopyError("Clipboard API is unavailable; nothing was copied.");
        return;
      }
      await navigator.clipboard.writeText(entry.result);
      const at = Date.now();
      setCopiedId(entry.id);
      setCopiedAt(at);
      if (copyTimer.current !== null) window.clearTimeout(copyTimer.current);
      copyTimer.current = window.setTimeout(() => {
        setCopiedId(null);
        setCopiedAt(null);
      }, HISTORY_COPY_FEEDBACK_MS);
    } catch {
      setCopyError("Clipboard copy failed; nothing was copied.");
    }
  }

  const copyFeedback = copiedId !== null && isCopyFeedbackActive(copiedAt, Date.now());

  return (
    <div className="gd-grid">
      <div className="gd-grid-wide">
        <Card
          title="History"
          subtitle="Approved items only · search title/result/app · grouped Today / Yesterday / Earlier · up/down navigation"
          badge={<StatusPill tone="info">demo data</StatusPill>}
          testId="history-screen"
        >
          <DemoBanner>
            Web preview demo history (approved-only); real session history appears when Tauri session data is present. No
            persisted TaskStore/history DB is wired.
          </DemoBanner>
          <div className="gd-toolbar-row" style={{ marginTop: 12 }}>
            <div style={{ flex: "1 1 280px", maxWidth: 440 }}>
              <SearchField
                aria-label="Search history"
                placeholder="Search title, result or app"
                value={query}
                onValueChange={(value) => {
                  setQuery(value);
                  setSelectedIndex(0);
                }}
              />
            </div>
            <StatusPill tone="neutral">
              {filtered.length} approved {filtered.length === 1 ? "entry" : "entries"}
            </StatusPill>
          </div>
          <div className="gd-hint" style={{ marginBottom: 12 }}>
            Search covers title, result and app name only; steps, raw commands, typed input and record IDs are not
            indexed. Failed steps are reduced to the action vocabulary.
          </div>

          <div
            className="gd-history-layout"
            tabIndex={0}
            onKeyDown={handleKeyDown}
            aria-label="History results — use Up and Down arrows to change selection"
            data-testid="history-layout"
          >
            <div className="gd-history-list">
              {flat.length === 0 ? (
                <EmptyState>No approved results match this search.</EmptyState>
              ) : (
                GROUP_TITLES.map(([key, label]) => {
                  const group = groups[key];
                  if (group.length === 0) return null;
                  return (
                    <section key={key} aria-label={`${label} entries`}>
                      <div className="gd-history-group-title">{label}</div>
                      <div className="gd-task-list">
                        {group.map((entry) => {
                          const index = flat.findIndex((item) => item.id === entry.id);
                          return (
                            <button
                              key={entry.id}
                              type="button"
                              className="gd-history-item"
                              aria-pressed={selected?.id === entry.id}
                              onClick={() => setSelectedIndex(index)}
                            >
                              <div className="gd-task-row-top">
                                <div className="gd-history-title">{entry.title}</div>
                                <StatusPill tone="ok">approved</StatusPill>
                              </div>
                              <div className="gd-history-meta">
                                {entry.app} · {formatTime(entry.atMs)} · {failedStepSummary(entry.steps)}
                              </div>
                            </button>
                          );
                        })}
                      </div>
                    </section>
                  );
                })
              )}
            </div>

            <div className="gd-preview-card" data-testid="history-detail">
              {selected ? (
                <>
                  <div className="gd-task-row-top">
                    <div>
                      <div className="gd-task-title">{selected.title}</div>
                      <div className="gd-task-meta">
                        {selected.app} · {formatTime(selected.atMs)} · index {safeIndex + 1} of {flat.length}
                      </div>
                    </div>
                    <StatusPill tone="ok">approved only</StatusPill>
                  </div>
                  <div className="gd-field-value" style={{ marginTop: 10 }}>
                    <div className="gd-field-label">Result</div>
                    <div className="gd-field-content">{selected.result}</div>
                  </div>
                  <div style={{ marginTop: 10 }}>
                    <div className="gd-field-label">Steps (failed steps show action word only)</div>
                    <ul className="gd-list" style={{ marginTop: 5 }}>
                      {selected.steps.map((step, index) => (
                        <li key={`${selected.id}-step-${index}`} className="gd-list-item">
                          {step.ok ? (
                            step.label
                          ) : (
                            <>
                              <StatusPill tone="warn">failed</StatusPill> <span className="gd-mono">{step.action}</span>
                            </>
                          )}
                        </li>
                      ))}
                    </ul>
                  </div>
                  <div className="gd-button-row" style={{ marginTop: 12 }}>
                    <Button size="sm" variant="filled" onClick={() => void copyResult(selected)}>
                      Copy result
                    </Button>
                    <span aria-live="polite" data-testid="copy-feedback">
                      {copyFeedback && copiedId === selected.id ? (
                        <StatusPill tone="ok">Copied (2s feedback)</StatusPill>
                      ) : null}
                    </span>
                  </div>
                  {copyError ? (
                    <Notice tone="bad">{copyError}</Notice>
                  ) : (
                    <div className="gd-hint" style={{ marginTop: 8 }}>
                      Copy shows feedback for {HISTORY_COPY_FEEDBACK_MS / 1000}s. Only approved items are recorded; raw
                      commands/inputs are never stored; older records remain readable.
                    </div>
                  )}
                </>
              ) : (
                <EmptyState>Select an approved history entry to inspect its result and sanitized steps.</EmptyState>
              )}
            </div>
          </div>
        </Card>
      </div>
    </div>
  );
}
