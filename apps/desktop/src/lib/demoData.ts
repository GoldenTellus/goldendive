// Demo-only data for screens whose backend is not wired. Clearly labeled in the UI.

import type { HistoryEntry } from "./history";

export function seedDemoHistory(nowMs: number): HistoryEntry[] {
  const date = new Date(nowMs);
  const startOfToday = new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
  const hour = 3_600_000;
  return [
    {
      id: "demo-history-1",
      title: "Summarize invoice in Safari",
      result: "Invoice #1042 total is $42.00; due on Friday.",
      app: "Safari",
      atMs: startOfToday + 9 * hour,
      approved: true,
      steps: [
        { ok: true, label: "opened Safari" },
        { ok: true, label: "read invoice page" },
        { ok: false, action: "click" },
      ],
    },
    {
      id: "demo-history-2",
      title: "Draft reply in Mail",
      result: "Draft saved in Mail — not sent.",
      app: "Mail",
      atMs: startOfToday + 11 * hour,
      approved: true,
      steps: [
        { ok: true, label: "focused Mail" },
        { ok: true, label: "typed reply" },
      ],
    },
    {
      id: "demo-history-3",
      title: "Check calendar conflicts",
      result: "No conflicts on Thursday afternoon.",
      app: "Calendar",
      atMs: startOfToday - 15 * hour,
      approved: true,
      steps: [{ ok: true, label: "opened Calendar" }],
    },
    {
      id: "demo-history-4",
      title: "Export slides to PDF",
      result: "Exported 12-slide PDF to ~/Documents.",
      app: "Keynote",
      atMs: startOfToday - 5 * 86_400_000,
      approved: true,
      steps: [{ ok: true, label: "opened Keynote" }],
    },
  ];
}
