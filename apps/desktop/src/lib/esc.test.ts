import { describe, expect, it } from "vitest";
import {
  DOUBLE_ESC_WINDOW_MS,
  createEscRuntime,
  createEscState,
  pressEsc,
} from "./esc";

describe("single Esc", () => {
  it("stops speech and clears ink without swallowing or stopping listening/task", () => {
    const runtime = createEscRuntime({ listening: true, speechActive: true, inkCount: 3, runActive: true });
    const result = pressEsc(createEscState(), "global", runtime, 1000);
    expect(result.action).toBe("stopSpeechClearInk");
    expect(result.runtime.speechActive).toBe(false);
    expect(result.runtime.inkCount).toBe(0);
    expect(result.runtime.listening).toBe(true);
    expect(result.runtime.runActive).toBe(true);
    expect(result.swallow).toBe(false);
    expect(result.killAll).toBe(false);
  });

  it("ignores injected Esc events", () => {
    const state = createEscState();
    const runtime = createEscRuntime({ listening: true, speechActive: true, inkCount: 2 });
    const result = pressEsc(state, "global", runtime, 1000, { trusted: false });
    expect(result.action).toBe("none");
    expect(result.state).toBe(state);
    expect(result.runtime).toBe(runtime);
    expect(result.killAll).toBe(false);
  });

  it("confirm Esc denies and is swallowed", () => {
    const runtime = createEscRuntime({ listening: true, runActive: true });
    const result = pressEsc(createEscState(), "confirm", runtime, 1000);
    expect(result.action).toBe("denyConfirm");
    expect(result.swallow).toBe(true);
    expect(result.runtime).toBe(runtime);
    expect(result.killAll).toBe(false);
  });

  it("text input and dialogs keep ownership of Esc", () => {
    for (const context of ["textInput", "dialog"] as const) {
      const runtime = createEscRuntime({ listening: true, speechActive: true, inkCount: 1, runActive: true });
      const result = pressEsc({ lastUserEscAtMs: 500 }, context, runtime, 1000);
      expect(result.action).toBe("fieldOwned");
      expect(result.swallow).toBe(false);
      expect(result.runtime).toBe(runtime);
      expect(result.state.lastUserEscAtMs).toBeNull();
    }
  });
});

describe("double Esc within 1s => killAll", () => {
  it("kills tasks/approvals/capture, clears speech/ink, sets label paused + listeningPaused", () => {
    const runtime = createEscRuntime({
      listening: true,
      speechActive: true,
      inkCount: 4,
      runActive: true,
      approvalPending: true,
      captureActive: true,
      label: "working",
    });
    const first = pressEsc(createEscState(), "global", runtime, 10_000);
    expect(first.killAll).toBe(false);
    const second = pressEsc(first.state, "global", first.runtime, 10_000 + DOUBLE_ESC_WINDOW_MS);
    expect(second.action).toBe("killAll");
    expect(second.killAll).toBe(true);
    expect(second.runtime).toMatchObject({
      listening: false,
      listeningPaused: true,
      speechActive: false,
      inkCount: 0,
      runActive: false,
      approvalPending: false,
      captureActive: false,
      label: "paused",
    });
    expect(second.swallow).toBe(false);
    expect(second.state.lastUserEscAtMs).toBeNull();
  });

  it("does not trigger killAll after the 1s window", () => {
    const runtime = createEscRuntime({ listening: true, runActive: true });
    const first = pressEsc(createEscState(), "global", runtime, 1000);
    const second = pressEsc(first.state, "global", first.runtime, 1000 + DOUBLE_ESC_WINDOW_MS + 1);
    expect(second.killAll).toBe(false);
    expect(second.action).toBe("stopSpeechClearInk");
    expect(second.runtime.runActive).toBe(true);
    expect(second.runtime.listening).toBe(true);
  });

  it("ignores injected second press when computing the double window", () => {
    const runtime = createEscRuntime({ listening: true, runActive: true });
    const first = pressEsc(createEscState(), "global", runtime, 1000);
    const injected = pressEsc(first.state, "global", first.runtime, 1500, { trusted: false });
    expect(injected.action).toBe("none");
    expect(injected.killAll).toBe(false);
  });
});

describe("HUD Esc order: stop listening -> stop run -> close", () => {
  it("walks the order across presses outside the double window", () => {
    const runtime = createEscRuntime({ listening: true, runActive: true, hudOpen: true });
    let state = createEscState();
    let current = runtime;

    const first = pressEsc(state, "hud", current, 1000);
    expect(first.action).toBe("hudStopListening");
    expect(first.runtime.listening).toBe(false);
    expect(first.runtime.runActive).toBe(true);
    expect(first.runtime.hudOpen).toBe(true);

    state = first.state;
    current = first.runtime;
    const second = pressEsc(state, "hud", current, 2000 + DOUBLE_ESC_WINDOW_MS);
    expect(second.action).toBe("hudStopRun");
    expect(second.runtime.runActive).toBe(false);
    expect(second.runtime.hudOpen).toBe(true);

    state = second.state;
    current = second.runtime;
    const third = pressEsc(state, "hud", current, 3000 + DOUBLE_ESC_WINDOW_MS * 2);
    expect(third.action).toBe("hudClose");
    expect(third.runtime.hudOpen).toBe(false);

    state = third.state;
    current = third.runtime;
    const fourth = pressEsc(state, "hud", current, 4000 + DOUBLE_ESC_WINDOW_MS * 3);
    expect(fourth.action).toBe("none");
  });

  it("double Esc in HUD still triggers killAll", () => {
    const runtime = createEscRuntime({ listening: true, runActive: true, hudOpen: true, approvalPending: true });
    const first = pressEsc(createEscState(), "hud", runtime, 1000);
    const second = pressEsc(first.state, "hud", first.runtime, 1200);
    expect(second.action).toBe("killAll");
    expect(second.runtime.listeningPaused).toBe(true);
    expect(second.runtime.approvalPending).toBe(false);
    expect(second.runtime.runActive).toBe(false);
  });
});
