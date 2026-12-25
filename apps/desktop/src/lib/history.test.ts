import { describe, expect, it } from "vitest";
import {
  HISTORY_COPY_FEEDBACK_MS,
  HISTORY_SEARCH_FIELDS,
  HistoryEntry,
  failedStepSummary,
  groupHistory,
  isCopyFeedbackActive,
  moveSelection,
  recordApprovedEntry,
  searchHistory,
  toActionWord,
} from "./history";

const now = new Date(2026, 11, 25, 12, 0, 0).getTime();
const today = new Date(2026, 11, 25, 9, 0, 0).getTime();
const yesterday = new Date(2026, 11, 24, 18, 0, 0).getTime();
const earlier = new Date(2026, 11, 20, 8, 0, 0).getTime();

const entries: HistoryEntry[] = [
  {
    id: "e1",
    title: "Summarize invoice",
    result: "Invoice total is $42",
    app: "Safari",
    atMs: today,
    approved: true,
    steps: [{ ok: true, label: "opened Safari" }, { ok: false, action: "click" }],
  },
  {
    id: "e2",
    title: "Draft reply",
    result: "Draft saved",
    app: "Mail",
    atMs: yesterday,
    approved: true,
    steps: [{ ok: true, label: "typed reply" }],
  },
  {
    id: "e3",
    title: "Old export",
    result: "Exported PDF",
    app: "Keynote",
    atMs: earlier,
    approved: true,
    steps: [],
  },
  {
    id: "e4",
    title: "Unapproved task",
    result: "Should not appear",
    app: "Notes",
    atMs: today,
    approved: false,
    steps: [],
  },
];

describe("history recording and privacy", () => {
  it("records only actually approved entries", () => {
    const denied = recordApprovedEntry([], {
      id: "nope",
      title: "Delete file",
      result: "deleted",
      app: "Finder",
      atMs: now,
      approved: false,
      steps: [{ ok: true, label: "delete" }],
    });
    expect(denied).toEqual([]);
    const kept = recordApprovedEntry([], {
      id: "yes",
      title: "Rename note",
      result: "renamed",
      app: "Notes",
      atMs: now,
      approved: true,
      steps: [{ ok: true, label: "rename" }],
    });
    expect(kept).toHaveLength(1);
    expect(kept[0].approved).toBe(true);
  });

  it("reduces failed steps to the action vocabulary and strips raw text", () => {
    expect(HISTORY_SEARCH_FIELDS).toEqual(["title", "result", "app"]);
    expect(toActionWord(" Click ")).toBe("click");
    expect(toActionWord("type_text")).toBe("type_text");
    expect(toActionWord("typed my password hunter2")).toBe("unknown");
    const sanitized = recordApprovedEntry([], {
      id: "e",
      title: "Task",
      result: "ok",
      app: "App",
      atMs: now,
      approved: true,
      steps: [{ ok: false, action: "typed secret hunter2" }],
    });
    expect(sanitized[0].steps).toEqual([{ ok: false, action: "unknown" }]);
    expect(JSON.stringify(sanitized)).not.toContain("hunter2");
    expect(failedStepSummary(entries[0].steps)).toBe("opened Safari · failed: click");
  });
});

describe("history search, grouping, navigation and copy feedback", () => {
  it("searches only title, result and app name", () => {
    expect(searchHistory(entries, "invoice").map((e) => e.id)).toEqual(["e1"]);
    expect(searchHistory(entries, "DRAFT").map((e) => e.id)).toEqual(["e2"]);
    expect(searchHistory(entries, "keynote").map((e) => e.id)).toEqual(["e3"]);
    expect(searchHistory(entries, "opened")).toEqual([]);
    expect(searchHistory(entries, "e2")).toEqual([]);
    expect(searchHistory(entries, "Should not appear")).toEqual([]);
    expect(searchHistory(entries, "").map((e) => e.id)).toEqual(["e1", "e2", "e3"]);
  });

  it("groups approved entries into today, yesterday and earlier", () => {
    const groups = groupHistory(entries, now);
    expect(groups.today.map((e) => e.id)).toEqual(["e1"]);
    expect(groups.yesterday.map((e) => e.id)).toEqual(["e2"]);
    expect(groups.earlier.map((e) => e.id)).toEqual(["e3"]);
  });

  it("moves selection with up/down and wraps", () => {
    expect(moveSelection(0, -1, "down")).toBe(-1);
    expect(moveSelection(3, 0, "down")).toBe(1);
    expect(moveSelection(3, 2, "down")).toBe(0);
    expect(moveSelection(3, 0, "up")).toBe(2);
    expect(moveSelection(3, -1, "down")).toBe(0);
  });

  it("shows copy feedback for exactly 2 seconds", () => {
    expect(HISTORY_COPY_FEEDBACK_MS).toBe(2000);
    expect(isCopyFeedbackActive(null, 1000)).toBe(false);
    expect(isCopyFeedbackActive(1000, 1000)).toBe(true);
    expect(isCopyFeedbackActive(1000, 2999)).toBe(true);
    expect(isCopyFeedbackActive(1000, 3000)).toBe(false);
    expect(isCopyFeedbackActive(2000, 1000)).toBe(false);
  });
});
