import { describe, expect, it } from "vitest";
import type { SessionStepEvent } from "./session";
import {
  SESSION_LIVE_STEP_LIMIT,
  liveStepsReducer,
  sessionStepBadge,
  sessionStepTone,
} from "./sessionSteps";

function step(index: number): SessionStepEvent {
  return {
    taskId: "task-7",
    event: "step_finished",
    planId: "plan-1",
    stepId: `s${index}`,
    op: "pointer.click",
    index,
    effect: "confirmed",
    ok: true,
    route: "helper",
  };
}

describe("live session step reducer", () => {
  it("appends events in order and bounds the list at 64", () => {
    let steps: SessionStepEvent[] = [];
    for (let i = 0; i < 70; i += 1) {
      steps = liveStepsReducer(steps, { type: "append", event: step(i) });
    }
    expect(steps).toHaveLength(SESSION_LIVE_STEP_LIMIT);
    expect(steps[0].index).toBe(6);
    expect(steps[steps.length - 1].index).toBe(69);
  });

  it("clears live steps on reset (new submit)", () => {
    const steps = liveStepsReducer([], { type: "append", event: step(0) });
    expect(steps).toHaveLength(1);
    expect(liveStepsReducer(steps, { type: "reset" })).toEqual([]);
  });

  it("derives tones and badges for finished, retry and wait events", () => {
    expect(sessionStepTone(step(0))).toBe("ok");
    expect(sessionStepBadge(step(0))).toBe("ok");
    const failed = { ...step(1), ok: false, errorCode: "element_not_found" };
    expect(sessionStepTone(failed)).toBe("bad");
    expect(sessionStepBadge(failed)).toBe("failed");
    const retry = { taskId: "task-7", event: "step_retry", attempt: 1, backoffMs: 250, errorCode: "timeout" };
    expect(sessionStepTone(retry)).toBe("bad");
    expect(sessionStepBadge(retry)).toBe("retry");
    const wait = { taskId: "task-7", event: "wait_finished", outcome: "timed_out" };
    expect(sessionStepTone(wait)).toBe("bad");
    expect(sessionStepBadge(wait)).toBe("timed_out");
  });
});
