// Six-clock timing fields (ADR-0001 §行为不变量 12): see/send/think/act/app/check.
// act is displayed split into act-waiting and waiting; totalMs sums the six primary fields.

export const SIX_CLOCK_KEYS = ["see", "send", "think", "act", "app", "check"] as const;
export type ClockKey = (typeof SIX_CLOCK_KEYS)[number];

export interface SixClockReport {
  seeMs: number;
  sendMs: number;
  thinkMs: number;
  actMs: number;
  appMs: number;
  checkMs: number;
  /** Split-out part of `act`: waiting to act. */
  actWaitingMs: number;
  /** Waiting state displayed alongside act-waiting. */
  waitingMs: number;
}

export const ZERO_SIX_CLOCKS: SixClockReport = {
  seeMs: 0,
  sendMs: 0,
  thinkMs: 0,
  actMs: 0,
  appMs: 0,
  checkMs: 0,
  actWaitingMs: 0,
  waitingMs: 0,
};

const CLOCK_FIELD: Record<ClockKey, keyof SixClockReport> = {
  see: "seeMs",
  send: "sendMs",
  think: "thinkMs",
  act: "actMs",
  app: "appMs",
  check: "checkMs",
};

export const CLOCK_LABELS: Record<ClockKey, string> = {
  see: "see",
  send: "send",
  think: "think",
  act: "act",
  app: "app",
  check: "check",
};

function safeMs(value: number): number {
  return Number.isFinite(value) ? Math.max(0, value) : 0;
}

export function clockValues(report: SixClockReport): Record<ClockKey, number> {
  return SIX_CLOCK_KEYS.reduce(
    (acc, key) => {
      acc[key] = safeMs(report[CLOCK_FIELD[key]]);
      return acc;
    },
    {} as Record<ClockKey, number>,
  );
}

/** totalMs = [see, send, think, act, app, check].sum — split fields are breakdowns, not added again. */
export function totalClockMs(report: SixClockReport): number {
  return SIX_CLOCK_KEYS.reduce((sum, key) => sum + safeMs(report[CLOCK_FIELD[key]]), 0);
}

export interface ClockSegment {
  key: ClockKey | "act-waiting" | "waiting";
  label: string;
  valueMs: number;
  kind: "clock" | "split";
}

/** Display order: six primary clocks, then the act split-out columns. */
export function clockSegments(report: SixClockReport): ClockSegment[] {
  const primary: ClockSegment[] = SIX_CLOCK_KEYS.map((key) => ({
    key,
    label: CLOCK_LABELS[key],
    valueMs: safeMs(report[CLOCK_FIELD[key]]),
    kind: "clock",
  }));
  return [
    ...primary,
    { key: "act-waiting", label: "act-waiting", valueMs: safeMs(report.actWaitingMs), kind: "split" },
    { key: "waiting", label: "waiting", valueMs: safeMs(report.waitingMs), kind: "split" },
  ];
}

export function formatMs(ms: number): string {
  const value = safeMs(ms);
  if (value < 1000) return `${Math.round(value)}ms`;
  return `${(value / 1000).toFixed(2)}s`;
}

export const SIX_CLOCK_DISPLAY_LOCATIONS = [
  "Task board: compact six-clock strip on every row/card",
  "Task details: full grid with act-waiting and waiting split columns",
  "History detail (future wiring): ClockReport joined by cmd_id to the session",
] as const;
