import { describe, expect, it } from "vitest";
import { createTauriBridge, mockBridge, type TauriInvoke } from "./bridge";
import { MOCK_VOICE_DETAIL, VOICE_EVENT_NAME } from "./voiceRuntime";
import {
  runningVoiceStatus,
  voiceDispatchView,
  voiceEvent,
  voiceOutcome,
  voiceStatus,
  voiceTurn,
} from "../test/voiceFixtures";

describe("Tauri bridge voice command mapping", () => {
  it("maps voice commands and camelCase args, returning live payloads unchanged", async () => {
    const calls: Array<{ command: string; args?: Record<string, unknown> }> = [];
    const idle = voiceStatus();
    const running = voiceOutcome({
      status: runningVoiceStatus({ mode: "ptt" }),
      events: [voiceEvent({ kind: "started", state: "running" })],
    });
    const invoke: TauriInvoke = async <T,>(
      command: string,
      args?: Record<string, unknown>,
    ): Promise<T> => {
      calls.push({ command, args });
      if (command === "voice_status") return idle as T;
      if (command === "voice_start") return running as T;
      if (command === "voice_poll") return voiceOutcome({ status: running.status }) as T;
      if (command === "voice_stop" || command === "voice_cancel") return voiceOutcome({ status: idle }) as T;
      if (command === "voice_ptt") return voiceOutcome({ status: running.status }) as T;
      if (command === "voice_speak") return voiceOutcome({ status: running.status }) as T;
      throw new Error(`unexpected ${command}`);
    };
    const bridge = createTauriBridge(invoke);

    const status = await bridge.voiceStatus();
    expect(status.source).toBe("tauri");
    expect(status.error).toBeUndefined();
    expect(status.data).toEqual(idle);

    const noInput = await bridge.voiceStart();
    expect(noInput.data.status.mode).toBe("ptt");
    expect(noInput.data.events[0].kind).toBe("started");

    await bridge.voiceStart({ mode: "ptt", language: "zh-CN", ttsVoice: "Ting-Ting" });
    await bridge.voiceStart({ mode: "continuous" });
    await bridge.voicePoll();
    await bridge.voiceStop();
    await bridge.voiceCancel();
    await bridge.voicePtt(true);
    await bridge.voicePtt(false);
    await bridge.voiceSpeak("hello from goldendive");

    expect(calls).toEqual([
      { command: "voice_status", args: undefined },
      { command: "voice_start", args: undefined },
      {
        command: "voice_start",
        args: { request: { mode: "ptt", language: "zh-CN", ttsVoice: "Ting-Ting" } },
      },
      { command: "voice_start", args: { request: { mode: "continuous" } } },
      { command: "voice_poll", args: undefined },
      { command: "voice_stop", args: undefined },
      { command: "voice_cancel", args: undefined },
      { command: "voice_ptt", args: { pressed: true } },
      { command: "voice_ptt", args: { pressed: false } },
      { command: "voice_speak", args: { text: "hello from goldendive" } },
    ]);
  });

  it("maps voice_take_turns and voice_dispatch_turns args and payloads", async () => {
    const calls: Array<{ command: string; args?: Record<string, unknown> }> = [];
    const turns = [voiceTurn({ utteranceId: 7, text: "click 10 20" })];
    const dispatch = voiceDispatchView();
    const invoke: TauriInvoke = async <T,>(
      command: string,
      args?: Record<string, unknown>,
    ): Promise<T> => {
      calls.push({ command, args });
      if (command === "voice_take_turns") return turns as T;
      if (command === "voice_dispatch_turns") return dispatch as T;
      throw new Error(`unexpected ${command}`);
    };
    const bridge = createTauriBridge(invoke);

    const taken = await bridge.voiceTakeTurns();
    expect(taken.source).toBe("tauri");
    expect(taken.error).toBeUndefined();
    expect(taken.data).toEqual(turns);

    const withArgs = await bridge.voiceDispatchTurns("background", ["Safari"], [7, 8]);
    expect(withArgs.source).toBe("tauri");
    expect(withArgs.error).toBeUndefined();
    expect(withArgs.data.mode).toBe("dry-run");
    expect(withArgs.data.turns[0].task?.taskId).toBe("task-9");

    const defaults = await bridge.voiceDispatchTurns();
    expect(defaults.error).toBeUndefined();

    expect(calls).toEqual([
      { command: "voice_take_turns", args: undefined },
      {
        command: "voice_dispatch_turns",
        args: { mode: "background", apps: ["Safari"], turnIds: [7, 8] },
      },
      { command: "voice_dispatch_turns", args: undefined },
    ]);
  });

  it("surfaces structured dispatch errors without fake success", async () => {
    const failures = [
      { status: 409, code: "no_pending_turns", message: "no finalized voice turns are pending" },
      { status: 400, code: "drive_not_supported", message: "drive requires consent" },
      { status: 409, code: "run_in_progress", message: "another agent run is in progress" },
      { status: 503, code: "planner_unavailable", message: "model planner unavailable" },
    ];
    for (const failure of failures) {
      const bridge = createTauriBridge(async () => {
        throw { status: failure.status, code: failure.code, message: failure.message };
      });
      const result = await bridge.voiceDispatchTurns("dry-run", undefined, [1]);
      expect(result.source).toBe("tauri");
      expect(result.error).toContain("voice_dispatch_turns");
      expect(result.errorCode).toBe(failure.code);
      expect(result.errorStatus).toBe(failure.status);
      expect(result.data).toEqual({ mode: "dry-run", turns: [] });
    }
  });

  it("surfaces structured 400/409/503 voice errors without fake success", async () => {
    const failures = [
      { command: "voice_start", status: 503, code: "provider_not_configured", message: "no STT provider" },
      { command: "voice_start", status: 503, code: "stt_key_missing", message: "OPENAI_API_KEY is not set" },
      { command: "voice_start", status: 503, code: "helper_unavailable", message: "helper socket missing" },
      { command: "voice_start", status: 400, code: "invalid_args", message: "mode must be 'continuous' or 'ptt'" },
      { command: "voice_speak", status: 409, code: "voice_not_started", message: "voice session is not started" },
    ];
    for (const failure of failures) {
      const invoke: TauriInvoke = async () => {
        throw { status: failure.status, code: failure.code, message: failure.message };
      };
      const bridge = createTauriBridge(invoke);
      const result =
        failure.command === "voice_speak"
          ? await bridge.voiceSpeak("hi")
          : await bridge.voiceStart({ mode: "ptt" });
      expect(result.source).toBe("tauri");
      expect(result.error).toContain(failure.command);
      expect(result.error).toContain(failure.message);
      expect(result.errorCode).toBe(failure.code);
      expect(result.errorStatus).toBe(failure.status);
      expect(result.data.status.state).toBe("failed");
      expect(result.data.status.active).toBe(false);
      expect(result.data.status.engineReady).toBe(false);
      expect(result.data.events).toEqual([]);
    }
  });

  it("marshals JSON-string errors and defaults plain IPC errors to ipc_error", async () => {
    const jsonBridge = createTauriBridge(async () => {
      throw JSON.stringify({ status: 409, code: "voice_not_started", message: "not started" });
    });
    const jsonResult = await jsonBridge.voiceSpeak("hello");
    expect(jsonResult.errorCode).toBe("voice_not_started");
    expect(jsonResult.errorStatus).toBe(409);
    expect(jsonResult.error).toContain("not started");

    const plainBridge = createTauriBridge(async () => {
      throw new Error("ipc unavailable");
    });
    const status = await plainBridge.voiceStatus();
    expect(status.source).toBe("tauri");
    expect(status.error).toContain("ipc unavailable");
    expect(status.errorCode).toBe("ipc_error");
    expect(status.data.state).toBe("failed");
    expect(status.data.helperCode).toBe("ipc_error");

    const poll = await plainBridge.voicePoll();
    expect(poll.errorCode).toBe("ipc_error");
    expect(poll.data.status.state).toBe("failed");
  });
});

describe("Tauri bridge voice event subscription", () => {
  it("subscribes to voice://event and unsubscribes", async () => {
    const listeners: Array<{ event: string; handler: (event: { payload: unknown }) => void }> = [];
    let unlistened = 0;
    const bridge = createTauriBridge(
      async () => {
        throw new Error("unused");
      },
      async <T,>(event: string, handler: (event: { payload: T }) => void): Promise<() => void> => {
        listeners.push({ event, handler: handler as (event: { payload: unknown }) => void });
        return () => {
          unlistened += 1;
        };
      },
    );
    const received: unknown[] = [];
    const unsubscribe = await bridge.subscribeVoiceEvent((event) => received.push(event));
    expect(listeners).toHaveLength(1);
    expect(listeners[0].event).toBe(VOICE_EVENT_NAME);
    const event = voiceEvent({ kind: "transcript_final", text: "hello", utteranceId: 3, source: "cloud" });
    listeners[0].handler({ payload: event });
    expect(received).toEqual([event]);
    unsubscribe();
    expect(unlistened).toBe(1);
  });

  it("treats a failing voice event listen as a no-op unlisten", async () => {
    const bridge = createTauriBridge(
      async () => {
        throw new Error("unused");
      },
      async () => {
        throw new Error("event listen denied");
      },
    );
    const unsubscribe = await bridge.subscribeVoiceEvent(() => {});
    expect(typeof unsubscribe).toBe("function");
    expect(() => unsubscribe()).not.toThrow();
  });
});

describe("mock bridge voice never claims success", () => {
  it("reports mock idle status with no live helper and rejects actions", async () => {
    const status = await mockBridge.voiceStatus();
    expect(status.source).toBe("mock");
    expect(status.data.state).toBe("idle");
    expect(status.data.helperAvailable).toBe(false);
    expect(status.data.helperCode).toBe("mock");
    expect(status.data.engineReady).toBe(false);

    for (const action of [
      () => mockBridge.voiceStart({ mode: "ptt" }),
      () => mockBridge.voicePoll(),
      () => mockBridge.voiceStop(),
      () => mockBridge.voiceCancel(),
      () => mockBridge.voicePtt(true),
      () => mockBridge.voiceSpeak("hello"),
    ]) {
      const result = await action();
      expect(result.source).toBe("mock");
      expect(result.error).toBe(MOCK_VOICE_DETAIL);
      expect(result.errorCode).toBe("mock");
      expect(result.data.status.state).toBe("failed");
      expect(result.data.events).toEqual([]);
    }
    const unsubscribe = await mockBridge.subscribeVoiceEvent(() => {});
    expect(typeof unsubscribe).toBe("function");
    expect(() => unsubscribe()).not.toThrow();

    const taken = await mockBridge.voiceTakeTurns();
    expect(taken.source).toBe("mock");
    expect(taken.error).toBe(MOCK_VOICE_DETAIL);
    expect(taken.errorCode).toBe("mock");
    expect(taken.data).toEqual([]);

    const dispatched = await mockBridge.voiceDispatchTurns("background");
    expect(dispatched.source).toBe("mock");
    expect(dispatched.error).toBe(MOCK_VOICE_DETAIL);
    expect(dispatched.errorCode).toBe("mock");
    expect(dispatched.data).toEqual({ mode: "background", turns: [] });
  });
});
