// History rules (ADR-0001 §行为不变量 13): search only title/result/app, approved-only,
// failed steps show action vocabulary only, groups Today/Yesterday/Earlier, copy feedback 2s.

export type HistoryActionWord =
  | "observe"
  | "click"
  | "type_text"
  | "press_key"
  | "scroll"
  | "wait"
  | "open_app"
  | "done"
  | "unknown";

export const HISTORY_ACTION_VOCABULARY: readonly HistoryActionWord[] = [
  "observe",
  "click",
  "type_text",
  "press_key",
  "scroll",
  "wait",
  "open_app",
  "done",
  "unknown",
];

export const HISTORY_COPY_FEEDBACK_MS = 2000;

export type HistoryStep =
  | { ok: true; label: string }
  | { ok: false; action: HistoryActionWord };

export interface HistoryEntry {
  id: string;
  title: string;
  result: string;
  app: string;
  atMs: number;
  approved: boolean;
  steps: HistoryStep[];
}

export interface HistoryDraft {
  id: string;
  title: string;
  result: string;
  app: string;
  atMs: number;
  approved: boolean;
  steps: Array<{ ok: true; label: string } | { ok: false; action: string }>;
}

/** Failed steps are reduced to a fixed action word; raw commands/typed input never appear. */
export function toActionWord(value: string): HistoryActionWord {
  const lower = value.trim().toLowerCase();
  return (HISTORY_ACTION_VOCABULARY as readonly string[]).includes(lower)
    ? (lower as HistoryActionWord)
    : "unknown";
}

export function sanitizeEntry(draft: HistoryDraft): HistoryEntry | null {
  if (!draft.approved) return null;
  return {
    id: draft.id,
    title: draft.title,
    result: draft.result,
    app: draft.app,
    atMs: draft.atMs,
    approved: true,
    steps: draft.steps.map((step) => (step.ok ? step : { ok: false as const, action: toActionWord(step.action) })),
  };
}

/** Only actually approved entries are recorded. */
export function recordApprovedEntry(entries: HistoryEntry[], draft: HistoryDraft): HistoryEntry[] {
  const entry = sanitizeEntry(draft);
  if (!entry) return entries;
  return [entry, ...entries];
}

export function approvedEntries(entries: HistoryEntry[]): HistoryEntry[] {
  return entries.filter((entry) => entry.approved);
}

export const HISTORY_SEARCH_FIELDS = ["title", "result", "app"] as const;

export function searchHistory(entries: HistoryEntry[], query: string): HistoryEntry[] {
  const needle = query.trim().toLowerCase();
  const approved = approvedEntries(entries);
  if (!needle) return approved;
  return approved.filter((entry) =>
    HISTORY_SEARCH_FIELDS.some((field) => entry[field].toLowerCase().includes(needle)),
  );
}

export interface HistoryGroups {
  today: HistoryEntry[];
  yesterday: HistoryEntry[];
  earlier: HistoryEntry[];
}

function localDayNumber(ms: number): number {
  const date = new Date(ms);
  return Math.floor(Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()) / 86_400_000);
}

export function groupHistory(entries: HistoryEntry[], nowMs: number): HistoryGroups {
  const sorted = [...approvedEntries(entries)].sort((a, b) => b.atMs - a.atMs);
  const today = localDayNumber(nowMs);
  const groups: HistoryGroups = { today: [], yesterday: [], earlier: [] };
  sorted.forEach((entry) => {
    const diff = today - localDayNumber(entry.atMs);
    if (diff <= 0) groups.today.push(entry);
    else if (diff === 1) groups.yesterday.push(entry);
    else groups.earlier.push(entry);
  });
  return groups;
}

/** Up/Down keyboard selection wraps around; empty list yields -1. */
export function moveSelection(count: number, currentIndex: number, direction: "up" | "down"): number {
  if (count <= 0) return -1;
  if (currentIndex < 0 || currentIndex >= count) return direction === "down" ? 0 : count - 1;
  const delta = direction === "down" ? 1 : -1;
  return (currentIndex + delta + count) % count;
}

export function isCopyFeedbackActive(copiedAtMs: number | null, nowMs: number): boolean {
  if (copiedAtMs === null) return false;
  return nowMs >= copiedAtMs && nowMs - copiedAtMs < HISTORY_COPY_FEEDBACK_MS;
}

export function flattenGroups(groups: HistoryGroups): HistoryEntry[] {
  return [...groups.today, ...groups.yesterday, ...groups.earlier];
}

export function failedStepSummary(steps: HistoryStep[]): string {
  return steps
    .map((step) => (step.ok ? step.label : `failed: ${step.action}`))
    .join(" · ");
}
