import { describe, expect, it } from "vitest";
import {
  POINT_BATCH_MAX_MS,
  POINT_DEFAULT_ENABLED,
  POINT_MARK_FADE_MS,
  POINT_RING_DEFAULT_SECONDS,
  POINT_RING_MAX_SECONDS,
  POINT_RING_MIN_SECONDS,
  addPointMark,
  clampRingSeconds,
  clearPointMarks,
  createPointState,
  markFadeRemainingMs,
  pointInvariants,
  pointOverlaySpec,
  tickPointMarks,
} from "./point";

describe("point overlay controls and invariants", () => {
  it("is off by default and ignores marks/requests until explicitly enabled", () => {
    expect(POINT_DEFAULT_ENABLED).toBe(false);
    const state = createPointState();
    expect(state.enabled).toBe(false);
    expect(state.ringSeconds).toBe(POINT_RING_DEFAULT_SECONDS);
    expect(addPointMark(state, "m1", "demo", 1000)).toBe(state);
  });

  it("fades marks after 3 seconds", () => {
    expect(POINT_MARK_FADE_MS).toBe(3000);
    let state = createPointState({ enabled: true });
    state = addPointMark(state, "m1", "demo", 10_000);
    expect(state.marks).toHaveLength(1);
    expect(markFadeRemainingMs(state.marks[0], 11_000)).toBe(2000);
    expect(tickPointMarks(state, 12_999).marks).toHaveLength(1);
    expect(tickPointMarks(state, 13_000).marks).toHaveLength(0);
    expect(clearPointMarks(state).marks).toHaveLength(0);
  });

  it("clamps ring duration to 2–30 seconds with default 6", () => {
    expect([POINT_RING_MIN_SECONDS, POINT_RING_MAX_SECONDS, POINT_RING_DEFAULT_SECONDS]).toEqual([2, 30, 6]);
    expect(clampRingSeconds(1)).toBe(2);
    expect(clampRingSeconds(99)).toBe(30);
    expect(clampRingSeconds(Number.NaN)).toBe(6);
    expect(createPointState({ ringSeconds: 12 }).ringSeconds).toBe(12);
  });

  it("uses screenSaver nonactivating click-through .none panel spec and 10-minute batches", () => {
    expect(pointOverlaySpec()).toMatchObject({
      kind: "point",
      level: "screenSaver",
      nonactivating: true,
      clickThrough: true,
      keyPolicy: "never",
      sharing: "none",
    });
    expect(POINT_BATCH_MAX_MS).toBe(600_000);
    expect(pointInvariants()).toEqual({
      level: "screenSaver",
      nonactivating: true,
      clickThrough: true,
      canBecomeKey: false,
      sharing: "none",
      markFadeMs: 3000,
      batchMaxMs: 600_000,
      skipOwnIgnoreMouseWindows: true,
    });
  });
});
