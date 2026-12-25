import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { BridgeData, DesktopBridge } from "./lib/bridgeTypes";
import { mockBridge } from "./lib/bridgeMock";
import { createVoiceStore } from "./lib/voiceStore";
import {
  VOICE_EVENT_LIMIT,
  VOICE_POLL_INTERVAL_MS,
  VOICE_TURN_LIMIT,
  voiceOutcomeUnavailable,
  type VoiceDispatchMode,
  type VoiceDispatchView,
  type VoiceEventView,
  type VoiceOutcomeView,
  type VoiceStartRequest,
  type VoiceStatusView,
  type VoiceTurnView,
} from "./lib/voiceRuntime";
import { useVoice } from "./hooks/useVoice";
import {
  runningVoiceStatus,
  tauriBridge,
  voiceDispatchView,
  voiceEvent,
  voiceOutcome,
  voiceStatus,
  voiceTurn,
} from "./test/voiceFixtures";

interface FakeHandlers {
  status?: () => BridgeData<VoiceStatusView> | Promise<BridgeData<VoiceStatusView>>;
  start?: (input?: VoiceStartRequest) => BridgeData<VoiceOutcomeView> | Promise<BridgeData<VoiceOutcomeView>>;
  poll?: () => BridgeData<VoiceOutcomeView> | Promise<BridgeData<VoiceOutcomeView>>;
  stop?: () => BridgeData<VoiceOutcomeView> | Promise<BridgeData<VoiceOutcomeView>>;
  cancel?: () => BridgeData<VoiceOutcomeView> | Promise<BridgeData<VoiceOutcomeView>>;
  ptt?: (pressed: boolean) => BridgeData<VoiceOutcomeView> | Promise<BridgeData<VoiceOutcomeView>>;
  speak?: (text: string) => BridgeData<VoiceOutcomeView> | Promise<BridgeData<VoiceOutcomeView>>;
  takeTurns?: () => BridgeData<VoiceTurnView[]> | Promise<BridgeData<VoiceTurnView[]>>;
  dispatchTurns?: (
    mode?: VoiceDispatchMode,
    apps?: string[],
    turnIds?: number[],
  ) => BridgeData<VoiceDispatchView> | Promise<BridgeData<VoiceDispatchView>>;
}

function fakeVoiceBridge(initialStatus: VoiceStatusView, handlers: FakeHandlers = {}) {
  let currentStatus = initialStatus;
  const calls: string[] = [];
  let listener: ((event: VoiceEventView) => void) | null = null;
  let unlistenCount = 0;
  const ok = <T,>(data: T): BridgeData<T> => ({ data, source: "tauri" });
  const bridge: DesktopBridge = tauriBridge({
    async voiceStatus() {
      calls.push("voice_status");
      return handlers.status ? handlers.status() : ok(currentStatus);
    },
    async voiceStart(input) {
      calls.push(`voice_start:${JSON.stringify(input ?? null)}`);
      return handlers.start
        ? handlers.start(input)
        : ok(voiceOutcome({ status: runningVoiceStatus(), events: [voiceEvent()] }));
    },
    async voicePoll() {
      calls.push("voice_poll");
      return handlers.poll ? handlers.poll() : ok(voiceOutcome({ status: currentStatus }));
    },
    async voiceStop() {
      calls.push("voice_stop");
      return handlers.stop
        ? handlers.stop()
        : ok(voiceOutcome({ status: voiceStatus({ state: "stopped" }) }));
    },
    async voiceCancel() {
      calls.push("voice_cancel");
      return handlers.cancel
        ? handlers.cancel()
        : ok(voiceOutcome({ status: voiceStatus({ state: "stopped" }) }));
    },
    async voicePtt(pressed) {
      calls.push(`voice_ptt:${pressed}`);
      return handlers.ptt ? handlers.ptt(pressed) : ok(voiceOutcome({ status: currentStatus }));
    },
    async voiceSpeak(text) {
      calls.push(`voice_speak:${text}`);
      return handlers.speak ? handlers.speak(text) : ok(voiceOutcome({ status: currentStatus }));
    },
    async voiceTakeTurns() {
      calls.push("voice_take_turns");
      return handlers.takeTurns ? handlers.takeTurns() : ok([]);
    },
    async voiceDispatchTurns(mode, apps, turnIds) {
      calls.push(
        `voice_dispatch_turns:${JSON.stringify({ mode: mode ?? null, apps: apps ?? null, turnIds: turnIds ?? null })}`,
      );
      return handlers.dispatchTurns
        ? handlers.dispatchTurns(mode, apps, turnIds)
        : ok(voiceDispatchView({ mode: mode ?? "dry-run", turns: [] }));
    },
    async subscribeVoiceEvent(handler) {
      calls.push("subscribe");
      listener = handler;
      return () => {
        unlistenCount += 1;
        listener = null;
      };
    },
  });
  return {
    bridge,
    calls,
    emit: (event: VoiceEventView) => listener?.(event),
    hasListener: () => listener !== null,
    unlistenCount: () => unlistenCount,
    setStatus: (next: VoiceStatusView) => {
      currentStatus = next;
    },
  };
}

function failed<T>(code: string, status: number, message: string): BridgeData<T> {
  return {
    data: voiceOutcomeUnavailable(message, code, "voice_action") as T,
    source: "tauri",
    error: `voice command failed: ${message}`,
    errorCode: code,
    errorStatus: status,
  };
}

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
});

describe("useVoice store lifecycle", () => {
  it("connects without auto-start, reads status once and disposes the subscription", async () => {
    const fake = fakeVoiceBridge(voiceStatus());
    const store = createVoiceStore(fake.bridge);
    expect(store.getState().loading).toBe(true);
    expect(store.getState().source).toBe("tauri");

    await store.connect();
    expect(fake.calls).toEqual(["subscribe", "voice_status"]);
    expect(fake.hasListener()).toBe(true);
    expect(store.getState().loading).toBe(false);
    expect(store.getState().status.state).toBe("idle");
    expect(fake.calls).not.toContain("voice_start:null");

    await vi.advanceTimersByTimeAsync(1_000);
    expect(fake.calls.filter((call) => call === "voice_poll")).toHaveLength(0);

    store.dispose();
    expect(fake.unlistenCount()).toBe(1);
    expect(fake.hasListener()).toBe(false);
  });

  it("polls voice_poll every 150ms only while running and stops on stop", async () => {
    let pollStatus: VoiceStatusView = runningVoiceStatus();
    let pollCount = 0;
    const fake = fakeVoiceBridge(runningVoiceStatus(), {
      poll: () => {
        pollCount += 1;
        return {
          data: voiceOutcome({
            status: pollStatus,
            events: [voiceEvent({ kind: "phase", phase: `tick-${pollCount}` })],
          }),
          source: "tauri",
        };
      },
    });
    const store = createVoiceStore(fake.bridge);
    await store.connect();
    expect(VOICE_POLL_INTERVAL_MS).toBe(150);
    expect(store.getState().status.state).toBe("running");

    await vi.advanceTimersByTimeAsync(150);
    expect(fake.calls.filter((call) => call === "voice_poll")).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(300);
    expect(fake.calls.filter((call) => call === "voice_poll")).toHaveLength(3);
    expect(store.getState().events.map((event) => event.phase)).toEqual(["tick-1", "tick-2", "tick-3"]);

    pollStatus = voiceStatus({ state: "stopped", engineReady: true });
    await vi.advanceTimersByTimeAsync(150);
    expect(store.getState().status.state).toBe("stopped");
    const afterStop = fake.calls.filter((call) => call === "voice_poll").length;
    await vi.advanceTimersByTimeAsync(1_000);
    expect(fake.calls.filter((call) => call === "voice_poll").length).toBe(afterStop);
    store.dispose();
  });

  it("does not overlap in-flight polls and stops polling after dispose", async () => {
    let resolvePoll!: (value: BridgeData<VoiceOutcomeView>) => void;
    const fake = fakeVoiceBridge(runningVoiceStatus(), {
      poll: () =>
        new Promise<BridgeData<VoiceOutcomeView>>((resolve) => {
          resolvePoll = resolve;
        }),
    });
    const store = createVoiceStore(fake.bridge);
    await store.connect();
    await vi.advanceTimersByTimeAsync(150);
    await vi.advanceTimersByTimeAsync(150);
    expect(fake.calls.filter((call) => call === "voice_poll")).toHaveLength(1);
    resolvePoll({ data: voiceOutcome({ status: runningVoiceStatus() }), source: "tauri" });
    await vi.advanceTimersByTimeAsync(150);
    expect(fake.calls.filter((call) => call === "voice_poll")).toHaveLength(2);

    store.dispose();
    await vi.advanceTimersByTimeAsync(600);
    expect(fake.calls.filter((call) => call === "voice_poll")).toHaveLength(2);
  });

  it("bounds events to 64 and suppresses voice://event echo duplicates", async () => {
    const fake = fakeVoiceBridge(runningVoiceStatus(), {
      poll: () =>
        ({
          data: voiceOutcome({
            status: runningVoiceStatus(),
            events: [
              voiceEvent({ kind: "transcript_final", text: "e71", utteranceId: 71 }),
              voiceEvent({ kind: "transcript_final", text: "e72", utteranceId: 72 }),
            ],
          }),
          source: "tauri",
        }),
    });
    const store = createVoiceStore(fake.bridge);
    await store.connect();
    for (let i = 1; i <= 70; i += 1) {
      fake.emit(voiceEvent({ kind: "transcript_partial", text: `e${i}`, utteranceId: i }));
    }
    let events = store.getState().events;
    expect(events).toHaveLength(VOICE_EVENT_LIMIT);
    expect(events[0].text).toBe("e7");
    expect(events[events.length - 1].text).toBe("e70");

    fake.emit(voiceEvent({ kind: "transcript_final", text: "e71", utteranceId: 71 }));
    events = store.getState().events;
    expect(events).toHaveLength(VOICE_EVENT_LIMIT);
    expect(events[events.length - 1].text).toBe("e71");

    await vi.advanceTimersByTimeAsync(150);
    events = store.getState().events;
    expect(events).toHaveLength(VOICE_EVENT_LIMIT);
    expect(events[events.length - 1].text).toBe("e72");
    expect(events.filter((event) => event.text === "e71")).toHaveLength(1);
    expect(events.filter((event) => event.text === "e72")).toHaveLength(1);

    store.clearEvents();
    expect(store.getState().events).toEqual([]);
    store.dispose();
  });

  it("ignores stale status responses after dispose", async () => {
    let resolveStatus!: (value: BridgeData<VoiceStatusView>) => void;
    const pending = new Promise<BridgeData<VoiceStatusView>>((resolve) => {
      resolveStatus = resolve;
    });
    const fake = fakeVoiceBridge(voiceStatus(), { status: () => pending });
    const store = createVoiceStore(fake.bridge);
    const connecting = store.connect();
    await Promise.resolve();
    await Promise.resolve();
    expect(fake.calls).toContain("voice_status");
    store.dispose();
    resolveStatus({ data: runningVoiceStatus(), source: "tauri" });
    await connecting;
    expect(store.getState().status.state).toBe("idle");
    expect(store.getState().loading).toBe(true);
    expect(fake.unlistenCount()).toBe(1);
    await vi.advanceTimersByTimeAsync(600);
    expect(fake.calls.filter((call) => call === "voice_poll")).toHaveLength(0);
  });
});

describe("useVoice actions", () => {
  it("starts with camelCase input, clears old events, and wires stop/cancel/ptt/speak", async () => {
    const fake = fakeVoiceBridge(voiceStatus(), {
      start: () => ({
        data: voiceOutcome({
          status: runningVoiceStatus({ mode: "ptt" }),
          events: [voiceEvent({ kind: "started", state: "running" })],
        }),
        source: "tauri",
      }),
      ptt: (pressed) => ({
        data: voiceOutcome({
          status: runningVoiceStatus({ mode: "ptt" }),
          events: [voiceEvent({ kind: "phase", phase: pressed ? "ptt-down" : "ptt-up" })],
        }),
        source: "tauri",
      }),
      speak: () => ({
        data: voiceOutcome({
          status: runningVoiceStatus({ mode: "ptt" }),
          events: [voiceEvent({ kind: "tts_audio_ended", reason: "finished", audioEndId: "a1" })],
        }),
        source: "tauri",
      }),
      stop: () => ({
        data: voiceOutcome({
          status: voiceStatus({ state: "stopped", engineReady: true, mode: "ptt" }),
          events: [voiceEvent({ kind: "stopped", state: "stopped" })],
        }),
        source: "tauri",
      }),
      cancel: () => ({
        data: voiceOutcome({
          status: voiceStatus({ state: "stopped", engineReady: true, mode: "ptt" }),
          events: [voiceEvent({ kind: "stopped", state: "stopped" })],
        }),
        source: "tauri",
      }),
    });
    const store = createVoiceStore(fake.bridge);
    await store.connect();
    fake.emit(voiceEvent({ kind: "phase", phase: "old" }));
    expect(store.getState().events).toHaveLength(1);

    const started = await store.start({ mode: "ptt", language: "en", ttsVoice: "Voice-1" });
    expect(started).toBe(true);
    expect(fake.calls).toContain(
      'voice_start:{"mode":"ptt","language":"en","ttsVoice":"Voice-1"}',
    );
    expect(store.getState().status.state).toBe("running");
    expect(store.getState().status.mode).toBe("ptt");
    expect(store.getState().events.map((event) => event.kind)).toEqual(["started"]);

    expect(await store.ptt(true)).toBe(true);
    expect(store.getState().pttPressed).toBe(true);
    expect(await store.ptt(false)).toBe(true);
    expect(store.getState().pttPressed).toBe(false);
    expect(fake.calls).toContain("voice_ptt:true");
    expect(fake.calls).toContain("voice_ptt:false");

    expect(await store.speak("hello")).toBe(true);
    expect(fake.calls).toContain("voice_speak:hello");
    expect(store.getState().events.some((event) => event.kind === "tts_audio_ended")).toBe(true);

    const speakCalls = fake.calls.filter((call) => call.startsWith("voice_speak:")).length;
    expect(await store.speak("   ")).toBe(false);
    expect(store.getState().errorCode).toBe("invalid_args");
    expect(store.getState().errorStatus).toBe(400);
    expect(await store.speak("x".repeat(2_001))).toBe(false);
    expect(fake.calls.filter((call) => call.startsWith("voice_speak:")).length).toBe(speakCalls);
    store.dismissError();
    expect(store.getState().error).toBeNull();

    expect(await store.stop()).toBe(true);
    expect(fake.calls).toContain("voice_stop");
    const afterStopKinds = store.getState().events.map((event) => event.kind);
    expect(afterStopKinds).toContain("started");
    expect(afterStopKinds).toContain("tts_audio_ended");
    expect(afterStopKinds).toContain("stopped");
    expect(store.getState().pttPressed).toBe(false);

    expect(await store.cancel()).toBe(true);
    expect(fake.calls).toContain("voice_cancel");
    store.dispose();
  });

  it("surfaces 400/409/503 structured errors without changing the last status", async () => {
    const cases: Array<{ code: string; status: number; action: "start" | "speak" }> = [
      { code: "provider_not_configured", status: 503, action: "start" },
      { code: "stt_key_missing", status: 503, action: "start" },
      { code: "helper_unavailable", status: 503, action: "start" },
      { code: "invalid_args", status: 400, action: "start" },
      { code: "voice_not_started", status: 409, action: "speak" },
    ];
    for (const scenario of cases) {
      const fake = fakeVoiceBridge(voiceStatus(), {
        start: () => failed(scenario.code, scenario.status, `${scenario.code} detail`),
        speak: () => failed(scenario.code, scenario.status, `${scenario.code} detail`),
      });
      const store = createVoiceStore(fake.bridge);
      await store.connect();
      const ok =
        scenario.action === "start"
          ? await store.start({ mode: "continuous" })
          : await store.speak("hello");
      expect(ok).toBe(false);
      const state = store.getState();
      expect(state.errorCode).toBe(scenario.code);
      expect(state.errorStatus).toBe(scenario.status);
      expect(state.error).toContain(`${scenario.code} detail`);
      expect(state.busy).toBe("idle");
      expect(state.status.state).toBe("idle");
      expect(state.events).toEqual([]);
      store.dispose();
    }
  });

  it("surfaces polling errors, marks the session failed and stops polling", async () => {
    const fake = fakeVoiceBridge(runningVoiceStatus(), {
      poll: () => failed("helper_unavailable", 503, "helper socket gone"),
    });
    const store = createVoiceStore(fake.bridge);
    await store.connect();
    await vi.advanceTimersByTimeAsync(150);
    expect(store.getState().status.state).toBe("failed");
    expect(store.getState().errorCode).toBe("helper_unavailable");
    expect(store.getState().errorStatus).toBe(503);
    const polls = fake.calls.filter((call) => call === "voice_poll").length;
    expect(polls).toBe(1);
    await vi.advanceTimersByTimeAsync(900);
    expect(fake.calls.filter((call) => call === "voice_poll").length).toBe(polls);
    store.dispose();
  });
});

describe("useVoice turn collection and session dispatch", () => {
  it("auto-collects bounded pending turns after polling only when pendingTurns > 0", async () => {
    const many = Array.from({ length: 20 }, (_, index) =>
      voiceTurn({ utteranceId: index + 1, text: `turn ${index + 1}`, atMs: index + 1 }),
    );
    const fake = fakeVoiceBridge(runningVoiceStatus(), {
      poll: () => ({
        data: voiceOutcome({ status: runningVoiceStatus({ pendingTurns: 1 }) }),
        source: "tauri",
      }),
      takeTurns: () => ({ data: many, source: "tauri" }),
    });
    const store = createVoiceStore(fake.bridge);
    await store.connect();
    expect(fake.calls.filter((call) => call === "voice_take_turns")).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(150);
    expect(fake.calls.filter((call) => call === "voice_take_turns")).toHaveLength(1);
    const state = store.getState();
    expect(state.turns).toHaveLength(VOICE_TURN_LIMIT);
    expect(state.turns[0].utteranceId).toBe(5);
    expect(state.turns[state.turns.length - 1].utteranceId).toBe(20);
    store.dispose();
  });

  it("dispatches selected turns with mode/ids, clears converted turns and keeps errors", async () => {
    const fake = fakeVoiceBridge(runningVoiceStatus(), {
      takeTurns: () => ({
        data: [
          voiceTurn({ utteranceId: 1 }),
          voiceTurn({ utteranceId: 2, text: "scroll 1 2", atMs: 2_000 }),
        ],
        source: "tauri",
      }),
      dispatchTurns: (mode, _apps, turnIds) => {
        const id = turnIds?.[0] ?? 0;
        if (id === 1) {
          return { data: voiceDispatchView({ mode: mode ?? "dry-run" }), source: "tauri" };
        }
        return {
          data: voiceDispatchView({
            mode: mode ?? "dry-run",
            turns: [
              {
                utteranceId: id,
                source: "cloud",
                atMs: 2_000,
                task: null,
                error: {
                  status: 409,
                  code: "run_in_progress",
                  message: "another agent run is in progress",
                },
              },
            ],
          }),
          source: "tauri",
        };
      },
    });
    const store = createVoiceStore(fake.bridge);
    await store.connect();
    expect(await store.collectTurns()).toBe(true);
    expect(store.getState().turns.map((turn) => turn.utteranceId)).toEqual([1, 2]);

    expect(await store.dispatchTurns([1], "dry-run")).toBe(true);
    expect(fake.calls).toContain(
      'voice_dispatch_turns:{"mode":"dry-run","apps":null,"turnIds":[1]}',
    );
    let state = store.getState();
    expect(state.busy).toBe("idle");
    expect(state.turns.map((turn) => turn.utteranceId)).toEqual([2]);
    expect(state.lastDispatch?.turns[0].task?.summary).toContain("dry-run");

    expect(await store.dispatchTurns([2], "background", ["Safari"])).toBe(true);
    expect(fake.calls).toContain(
      'voice_dispatch_turns:{"mode":"background","apps":["Safari"],"turnIds":[2]}',
    );
    state = store.getState();
    expect(state.turns.map((turn) => turn.utteranceId)).toEqual([2]);
    expect(state.lastDispatch?.turns[0].error?.code).toBe("run_in_progress");
    store.dispose();
  });

  it("surfaces dispatch request errors and local validation without clearing turns", async () => {
    const fake = fakeVoiceBridge(runningVoiceStatus(), {
      takeTurns: () => ({ data: [voiceTurn({ utteranceId: 3 })], source: "tauri" }),
      dispatchTurns: () => ({
        data: { mode: "background", turns: [] },
        source: "tauri",
        error: "voice_dispatch_turns failed: no pending turns",
        errorCode: "no_pending_turns",
        errorStatus: 409,
      }),
    });
    const store = createVoiceStore(fake.bridge);
    await store.connect();
    await store.collectTurns();

    expect(await store.dispatchTurns([])).toBe(false);
    expect(store.getState().errorCode).toBe("invalid_args");
    expect(store.getState().turns).toHaveLength(1);

    expect(await store.dispatchTurns([3], "drive" as never)).toBe(false);
    expect(store.getState().errorCode).toBe("invalid_args");

    expect(await store.dispatchTurns([3], "background")).toBe(false);
    const state = store.getState();
    expect(state.busy).toBe("idle");
    expect(state.errorCode).toBe("no_pending_turns");
    expect(state.errorStatus).toBe(409);
    expect(state.turns).toHaveLength(1);
    store.dispose();
  });
});

function SsrProbe() {
  const voice = useVoice(mockBridge);
  return (
    <div>
      {voice.source}|{voice.status.state}|{voice.status.helperCode}|{voice.events.length}|
      {typeof voice.start}|{typeof voice.ptt}|{typeof voice.speak}
    </div>
  );
}

describe("useVoice hook", () => {
  it("renders the initial mock snapshot in SSR and never auto-starts voice", () => {
    const html = renderToStaticMarkup(<SsrProbe />);
    expect(html).toContain("mock|idle|mock|0|function|function|function");
    expect(html).not.toContain("running");
  });
});
