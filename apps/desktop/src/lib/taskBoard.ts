// Task board rules (ADR-0001 §行为不变量 15): max 4 rows, 6s no-step => completed,
// 20s => removed, overflow shown as +N.

import { SixClockReport, ZERO_SIX_CLOCKS } from "./clocks";

export type TaskStatus = "active" | "completed";

export interface TaskItem {
  id: string;
  title: string;
  app: string;
  lastStepAtMs: number;
  completedAtMs: number | null;
  stepCount: number;
  clocks: SixClockReport;
}

export interface TaskBoardState {
  tasks: TaskItem[];
}

export const TASK_BOARD_MAX_VISIBLE = 4;
export const TASK_BOARD_COMPLETE_AFTER_MS = 6000;
export const TASK_BOARD_REMOVE_AFTER_MS = 20000;

export interface BoardRow extends TaskItem {
  status: TaskStatus;
}

export interface BoardView {
  visible: BoardRow[];
  overflowCount: number;
  totalCount: number;
}

function rowFor(task: TaskItem, nowMs: number): BoardRow | null {
  const idleFor = nowMs - task.lastStepAtMs;
  if (idleFor >= TASK_BOARD_REMOVE_AFTER_MS) return null;
  const completed = idleFor >= TASK_BOARD_COMPLETE_AFTER_MS;
  return {
    ...task,
    completedAtMs: completed ? task.lastStepAtMs + TASK_BOARD_COMPLETE_AFTER_MS : null,
    status: completed ? "completed" : "active",
  };
}

/** Applies 6s completion and 20s removal against a supplied clock (pure). */
export function tickTaskBoard(state: TaskBoardState, nowMs: number): TaskBoardState {
  const tasks = state.tasks
    .map((task) => rowFor(task, nowMs))
    .filter((row): row is BoardRow => row !== null)
    .map(({ status: _status, ...task }) => task);
  return { tasks };
}

/** Most recent steps first; stable for ties. Top 4 visible, remainder collapses to +N. */
export function boardView(state: TaskBoardState, nowMs: number): BoardView {
  const rows: BoardRow[] = [];
  state.tasks.forEach((task) => {
    const row = rowFor(task, nowMs);
    if (row) rows.push(row);
  });
  rows.sort((a, b) => b.lastStepAtMs - a.lastStepAtMs);
  return {
    visible: rows.slice(0, TASK_BOARD_MAX_VISIBLE),
    overflowCount: Math.max(0, rows.length - TASK_BOARD_MAX_VISIBLE),
    totalCount: rows.length,
  };
}

export function addTask(state: TaskBoardState, task: TaskItem): TaskBoardState {
  return { tasks: [...state.tasks, task] };
}

export function recordTaskStep(
  state: TaskBoardState,
  id: string,
  stepAtMs: number,
  clocks?: SixClockReport,
): TaskBoardState {
  return {
    tasks: state.tasks.map((task) =>
      task.id === id
        ? {
            ...task,
            lastStepAtMs: stepAtMs,
            completedAtMs: null,
            stepCount: task.stepCount + 1,
            clocks: clocks ?? task.clocks,
          }
        : task,
    ),
  };
}

export function seedDemoTasks(nowMs: number): TaskBoardState {
  const base: Array<[string, string, string, number, number, Partial<SixClockReport>]> = [
    ["Summarize invoice in Safari", "Safari", "active", 1000, 3, { seeMs: 120, sendMs: 90, thinkMs: 420, actMs: 510, appMs: 180, checkMs: 70, actWaitingMs: 130, waitingMs: 80 }],
    ["Draft reply in Mail", "Mail", "active", 3000, 2, { seeMs: 150, sendMs: 110, thinkMs: 680, actMs: 230, appMs: 210, checkMs: 60, actWaitingMs: 60, waitingMs: 40 }],
    ["Fix chart in Numbers", "Numbers", "active", 7000, 4, { seeMs: 200, sendMs: 130, thinkMs: 900, actMs: 1600, appMs: 450, checkMs: 140, actWaitingMs: 500, waitingMs: 300 }],
    ["Check calendar conflicts", "Calendar", "active", 12000, 2, { seeMs: 140, sendMs: 80, thinkMs: 360, actMs: 280, appMs: 120, checkMs: 50, actWaitingMs: 80, waitingMs: 30 }],
    ["Export slides to PDF", "Keynote", "active", 1600, 1, { seeMs: 90, sendMs: 70, thinkMs: 250, actMs: 100, appMs: 60, checkMs: 20, actWaitingMs: 20, waitingMs: 10 }],
  ];
  return {
    tasks: base.map(([title, app, _status, ageMs, stepCount, clocks]) => ({
      id: `demo-${app.toLowerCase()}`,
      title,
      app,
      lastStepAtMs: nowMs - ageMs,
      completedAtMs: null,
      stepCount,
      clocks: { ...ZERO_SIX_CLOCKS, ...clocks },
    })),
  };
}
