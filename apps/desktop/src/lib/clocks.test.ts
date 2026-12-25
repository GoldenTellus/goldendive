import { describe, expect, it } from "vitest";
import {
  SIX_CLOCK_KEYS,
  ZERO_SIX_CLOCKS,
  clockSegments,
  clockValues,
  formatMs,
  totalClockMs,
} from "./clocks";

const sample = {
  seeMs: 100,
  sendMs: 200,
  thinkMs: 300,
  actMs: 400,
  appMs: 500,
  checkMs: 600,
  actWaitingMs: 50,
  waitingMs: 70,
};

describe("six clocks", () => {
  it("keeps the six primary keys in order", () => {
    expect([...SIX_CLOCK_KEYS]).toEqual(["see", "send", "think", "act", "app", "check"]);
  });

  it("sums six primary clocks only; split fields are not double-counted", () => {
    expect(totalClockMs(sample)).toBe(2100);
    expect(totalClockMs(ZERO_SIX_CLOCKS)).toBe(0);
    expect(totalClockMs({ ...sample, seeMs: -5 })).toBe(2000);
  });

  it("renders six clocks plus act-waiting and waiting split columns", () => {
    const segments = clockSegments(sample);
    expect(segments.map((segment) => segment.key)).toEqual([
      "see",
      "send",
      "think",
      "act",
      "app",
      "check",
      "act-waiting",
      "waiting",
    ]);
    expect(segments.filter((segment) => segment.kind === "clock")).toHaveLength(6);
    expect(segments.filter((segment) => segment.kind === "split")).toHaveLength(2);
    expect(segments[6]).toMatchObject({ key: "act-waiting", valueMs: 50, label: "act-waiting" });
    expect(segments[7]).toMatchObject({ key: "waiting", valueMs: 70, label: "waiting" });
  });

  it("formats millisecond/second displays safely", () => {
    expect(formatMs(0)).toBe("0ms");
    expect(formatMs(999)).toBe("999ms");
    expect(formatMs(1000)).toBe("1.00s");
    expect(formatMs(1234)).toBe("1.23s");
    expect(formatMs(-50)).toBe("0ms");
    expect(formatMs(Number.NaN)).toBe("0ms");
  });

  it("extracts values keyed by clock names", () => {
    expect(clockValues(sample)).toEqual({
      see: 100,
      send: 200,
      think: 300,
      act: 400,
      app: 500,
      check: 600,
    });
  });
});
