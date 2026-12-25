import { describe, expect, it } from "vitest";
import { createMockBackendData } from "./bridgeMock";
import {
  HELPER_TCC_NOTE,
  MOCK_HELPER_LIFECYCLE_DETAIL,
  createMockHelperLifecycle,
  formatTccFlag,
  helperCanStart,
  helperCanStop,
  helperLifecycleLabel,
  helperLifecycleTone,
  helperLifecycleUnavailable,
  type HelperLifecycleStatus,
} from "./helperLifecycle";

function liveStatus(overrides: Partial<HelperLifecycleStatus> = {}): HelperLifecycleStatus {
  return {
    state: "running",
    ok: true,
    code: "started",
    detail: "helper started by this app (pid=4242) at /tmp/native.sock",
    simulated: false,
    liveProbe: true,
    ownedByApp: true,
    running: true,
    socketPath: "/tmp/native.sock",
    pid: 4242,
    startedAtMs: 1234,
    tokenInMemory: true,
    authRequired: true,
    helperVersion: "0.1.0",
    health: {
      state: "ok",
      available: true,
      code: "ok",
      simulated: false,
      liveProbe: true,
      detail: "helper health ok",
      socketPath: "/tmp/native.sock",
      pid: 4242,
      helperVersion: "0.1.0",
      authRequired: true,
    },
    preflight: {
      binaryPath: "/Applications/goldendive.app/Contents/MacOS/goldendive",
      binaryExists: true,
      binaryExecutable: true,
      tccProbed: true,
      tccNote: HELPER_TCC_NOTE,
      accessibility: true,
      screenRecording: false,
      inputMonitoring: null,
      issues: [],
    },
    outputTail: null,
    lastError: null,
    ...overrides,
  };
}

describe("helper lifecycle pure helpers", () => {
  it("maps states to honest labels and pill tones", () => {
    expect(helperLifecycleTone("running")).toBe("ok");
    expect(helperLifecycleTone("external")).toBe("ok");
    expect(helperLifecycleTone("auth_required")).toBe("warn");
    expect(helperLifecycleTone("stopped")).toBe("warn");
    expect(helperLifecycleTone("error")).toBe("bad");
    expect(helperLifecycleTone("mock")).toBe("neutral");
    expect(helperLifecycleLabel("running")).toContain("started by app");
    expect(helperLifecycleLabel("auth_required")).toBe("auth required");
    expect(helperLifecycleLabel("unavailable")).toContain("not running");
    expect(helperLifecycleLabel("weird")).toBe("weird");
  });

  it("only allows start/stop for real, non-mock lifecycle states", () => {
    const owned = liveStatus();
    expect(helperCanStart(owned)).toBe(false);
    expect(helperCanStop(owned)).toBe(true);

    const external = liveStatus({
      state: "external",
      code: "already_running",
      ownedByApp: false,
      running: true,
      tokenInMemory: false,
    });
    expect(helperCanStart(external)).toBe(true);
    expect(helperCanStop(external)).toBe(false);

    const authRequired = liveStatus({
      state: "auth_required",
      ok: false,
      code: "auth_failed",
      ownedByApp: false,
      running: true,
      tokenInMemory: false,
    });
    expect(helperCanStop(authRequired)).toBe(false);

    const mock = createMockHelperLifecycle(createMockBackendData().helper);
    expect(helperCanStart(mock)).toBe(false);
    expect(helperCanStop(mock)).toBe(false);
  });

  it("mock lifecycle is labelled simulated and never claims success", () => {
    const mock = createMockHelperLifecycle(createMockBackendData().helper);
    expect(mock.state).toBe("mock");
    expect(mock.simulated).toBe(true);
    expect(mock.liveProbe).toBe(false);
    expect(mock.ok).toBe(false);
    expect(mock.running).toBe(false);
    expect(mock.ownedByApp).toBe(false);
    expect(mock.tokenInMemory).toBe(false);
    expect(mock.detail).toContain(MOCK_HELPER_LIFECYCLE_DETAIL);
    expect(mock.preflight.tccNote).toBe(HELPER_TCC_NOTE);
  });

  it("IPC-unavailable fallback is structured and not simulated", () => {
    const unavailable = helperLifecycleUnavailable("ipc broken", "ipc_error", "helper_status");
    expect(unavailable.state).toBe("error");
    expect(unavailable.ok).toBe(false);
    expect(unavailable.code).toBe("ipc_error");
    expect(unavailable.simulated).toBe(false);
    expect(unavailable.liveProbe).toBe(false);
    expect(unavailable.detail).toContain("helper_status command failed: ipc broken");
    expect(unavailable.health.available).toBe(false);
    expect(unavailable.health.code).toBe("ipc_error");
    expect(unavailable.preflight.issues[0]).toContain("helper_status command failed");
  });

  it("formats TCC flags and keeps the explicit TCC note", () => {
    expect(formatTccFlag(true)).toBe("granted");
    expect(formatTccFlag(false)).toBe("not granted");
    expect(formatTccFlag(null)).toBe("unknown");
    expect(formatTccFlag(undefined)).toBe("unknown");
    expect(HELPER_TCC_NOTE).toContain("TCC");
    expect(HELPER_TCC_NOTE).toContain("never runs tccutil");
  });
});
