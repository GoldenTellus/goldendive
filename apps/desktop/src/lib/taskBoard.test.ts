import { describe, expect, it } from "vitest";
import { ZERO_SIX_CLOCKS } from "./clocks";
import {
  TASK_BOARD_COMPLETE_AFTER_MS,
  TASK_BOARD_MAX_VISIBLE,
  TASK_BOARD_REMOVE_AFTER_MS,
  TaskBoardState,
  TaskItem,
  addTask,
  boardView,
  recordTaskStep,
  seedDemoTasks,
  tickTaskBoard,
} from "./taskBoard";

function task(id: string, ageMs: number, nowMs: number): TaskItem {
  return {
    id,
    title: `Task ${id}`,
    app: "Safari",
    lastStepAtMs: nowMs - ageMs,
    completedAtMs: null,
    stepCount: 1,
    clocks: { ...ZERO_SIX_CLOCKS },
  };
}

describe("task board 6s / 20s / 4 rows / +N", () => {
  const now = 100_000;

  it("marks completed at 6s with no steps and removes at 20s", () => {
    expect(TASK_BOARD_COMPLETE_AFTER_MS).toBe(6000);
    expect(TASK_BOARD_REMOVE_AFTER_MS).toBe(20000);
    const state: TaskBoardState = { tasks: [task("a", 5999, now), task("b", 6000, now), task("c", 19_999, now), task("d", 20_000, now)] };
    const view = boardView(state, now);
    expect(view.visible.map((row) => row.id)).toEqual(["a", "b", "c"]);
    expect(view.visible.find((row) => row.id === "a")?.status).toBe("active");
    expect(view.visible.find((row) => row.id === "b")?.status).toBe("completed");
    expect(view.visible.find((row) => row.id === "c")?.status).toBe("completed");
    expect(view.totalCount).toBe(3);
  });

  it("caps visible rows at 4 and reports overflow +N", () => {
    expect(TASK_BOARD_MAX_VISIBLE).toBe(4);
    let state: TaskBoardState = { tasks: [] };
    for (let i = 0; i < 6; i += 1) state = addTask(state, task(`t${i}`, i * 100, now));
    const view = boardView(state, now);
    expect(view.visible).toHaveLength(4);
    expect(view.visible.map((row) => row.id)).toEqual(["t0", "t1", "t2", "t3"]);
    expect(view.overflowCount).toBe(2);
    expect(view.totalCount).toBe(6);
  });

  it("drops removed tasks in tickTaskBoard and exposes status-computed rows", () => {
    const state: TaskBoardState = { tasks: [task("old", 20_000, now), task("mid", 7000, now), task("new", 100, now)] };
    const next = tickTaskBoard(state, now);
    expect(next.tasks.map((t) => t.id)).toEqual(["mid", "new"]);
    expect("status" in next.tasks[0]).toBe(false);
    expect(boardView(next, now).visible.find((row) => row.id === "mid")?.status).toBe("completed");
  });

  it("resets completion when a new step arrives and updates clocks", () => {
    const state: TaskBoardState = { tasks: [task("live", 7000, now)] };
    const clocks = { ...ZERO_SIX_CLOCKS, seeMs: 42 };
    const next = recordTaskStep(state, "live", now, clocks);
    const row = boardView(next, now).visible[0];
    expect(row.status).toBe("active");
    expect(row.stepCount).toBe(2);
    expect(row.lastStepAtMs).toBe(now);
    expect(row.clocks.seeMs).toBe(42);
  });

  it("seeds demo data with overflow +1 and a completed row", () => {
    const seeded = seedDemoTasks(now);
    const view = boardView(seeded, now);
    expect(view.visible).toHaveLength(4);
    expect(view.overflowCount).toBe(1);
    expect(view.visible.some((row) => row.status === "completed")).toBe(true);
    expect(view.visible.every((row) => row.clocks !== undefined)).toBe(true);
  });
});
