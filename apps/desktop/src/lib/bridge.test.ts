import { describe, expect, it } from "vitest";
import {
  OWNER_STEPS,
  REQUIRED_PERMISSION_ORDER,
  TAURI_COMMANDS,
  createBridge,
  createMockBackendData,
  createTauriBridge,
  mockBridge,
  mockPanelSpecs,
  type BackendStatus,
  type HelperHealth,
  type RelayCounters,
  type RelayState,
  type TauriInvoke,
} from "./bridge";
import {
  PANEL_STATE_EVENT,
  createPanelSnapshot,
  type PanelId,
  type PanelSnapshot,
} from "./panelWindows";

function zeroCounters(overrides: Partial<RelayCounters> = {}): RelayCounters {
  return {
    events: 0,
    relayed: 0,
    passed: 0,
    consumed: 0,
    relayReports: 0,
    relayKbd: 0,
    relayPointing: 0,
    relayScroll: 0,
    resets: 0,
    resetsOverflow: 0,
    resetsTakeover: 0,
    resetsOffline: 0,
    resetsRecovery: 0,
    resetsExit: 0,
    watchdogMouseReleases: 0,
    watchdogKbdReleases: 0,
    f42Stamps: 0,
    f42Strips: 0,
    forceLocks: 0,
    forceLockDenials: 0,
    safetyDenials: 0,
    senderRejections: 0,
    shapeRejections: 0,
    imeBypass: 0,
    sysdefPassthrough: 0,
    tapRetired: 0,
    warpFallbacks: 0,
    cursorSteps: 0,
    movesCoalesced: 0,
    evictedMoves: 0,
    droppedMoves: 0,
    scrollDeferred: 0,
    bridgeFailures: 0,
    helperNoop: 0,
    ...overrides,
  };
}

function liveHelper(overrides: Partial<HelperHealth> = {}): HelperHealth {
  return {
    state: "ok",
    available: true,
    code: "ok",
    simulated: false,
    liveProbe: true,
    detail: "helper health ok at /tmp/native.sock (pid=4242, version=0.1.0, session=active)",
    socketPath: "/tmp/native.sock",
    pid: 4242,
    helperVersion: "0.1.0",
    authRequired: false,
    session: "active",
    accessibility: true,
    screenRecording: true,
    ...overrides,
  };
}

function liveRelay(overrides: Partial<RelayState> = {}): RelayState {
  return {
    state: "running",
    available: true,
    code: "ok",
    simulated: false,
    liveProbe: true,
    detail:
      "relay worker run at /tmp/relay.sock · safety(enabled=true, failClosed=true, requireConfirmation=true, highRisk=false, confirmationPending=false, last=allow) · bridge(kind=vhid, ready=true, connected=true, detail=ok) · taps(complete=true, prereqsReady=true, rebuilds=0, disabled=0) · counters(events=10, relayed=4, passed=5, consumed=4, safetyDenials=2, bridgeFailures=1)",
    socketPath: "/tmp/relay.sock",
    mode: "run",
    schemaVersion: "goldendive.input-relay.status.v1",
    safety: {
      enabled: true,
      failClosed: true,
      requireConfirmation: true,
      highRisk: false,
      confirmationPending: false,
      confirmationRemainingMs: 0,
      last: "allow",
    },
    bridge: {
      kind: "vhid",
      ready: true,
      connected: true,
      kbdReady: true,
      pointingReady: false,
      driverActivated: true,
      driverConnected: true,
      versionMismatch: false,
      bridgePid: 99,
      reportsSent: 12,
      reportsFailed: 1,
      detail: "ok",
    },
    taps: {
      createdMask: 31,
      complete: true,
      prereqsReady: true,
      rebuilds: 0,
      disabledCount: 0,
    },
    counters: zeroCounters({ events: 10, relayed: 4, passed: 5, consumed: 4, safetyDenials: 2, bridgeFailures: 1 }),
    forceLock: { state: "unlocked", reason: "none" },
    ...overrides,
  };
}

function liveStatus(helper = liveHelper(), relay = liveRelay()): BackendStatus {
  const mock = createMockBackendData();
  return {
    ...mock.status,
    simulated: false,
    liveProbe: true,
    backendWiring: "Read-only live probes: helper health and relay worker status over Unix sockets.",
    session: { ...mock.status.session, simulated: true },
    helper,
    relay,
  };
}

function unavailableHelper(code: string): HelperHealth {
  return {
    state: "unavailable",
    available: false,
    code,
    simulated: false,
    liveProbe: true,
    detail: `helper probe ${code}`,
    socketPath: "/tmp/native.sock",
  };
}

function unavailableRelay(code: string): RelayState {
  return {
    state: "unavailable",
    available: false,
    code,
    simulated: false,
    liveProbe: true,
    detail: `relay probe ${code}`,
    socketPath: "/tmp/relay.sock",
  };
}

describe("mock bridge never claims live success", () => {
  it("marks every payload as simulated/mock and not connected", async () => {
    expect(mockBridge.kind).toBe("mock");
    const status = await mockBridge.getStatus();
    expect(status.source).toBe("mock");
    expect(status.data.simulated).toBe(true);
    expect(status.data.liveProbe).toBe(false);
    expect(status.data.helper.state).toBe("notConnected");
    expect(status.data.helper.available).toBe(false);
    expect(status.data.helper.code).toBe("mock");
    expect(status.data.helper.simulated).toBe(true);
    expect(status.data.helper.liveProbe).toBe(false);
    expect(status.data.relay.state).toBe("unconfigured");
    expect(status.data.relay.available).toBe(false);
    expect(status.data.relay.code).toBe("mock");
    expect(status.data.relay.simulated).toBe(true);
    expect(status.data.relay.liveProbe).toBe(false);
    expect(status.data.session.simulated).toBe(true);
    expect(status.data.session.state).toBe("inactive");
    expect(status.data.backendWiring).toContain("unavailable");
    expect(status.data.backendWiring).toContain("Web preview mock");
    expect(status.data.backendWiring).not.toContain("not wired");
    expect(status.data.commands).toEqual([...TAURI_COMMANDS]);

    const version = await mockBridge.getVersion();
    expect(version.data.tauriVersion).toContain("mock");
    const helper = await mockBridge.getHelperHealth();
    expect(helper.data.state).not.toBe("ok");
    expect(helper.data.liveProbe).toBe(false);
    const relay = await mockBridge.getRelayState();
    expect(relay.data.state).not.toBe("configured");
    expect(relay.data.liveProbe).toBe(false);
  });

  it("returns mock panel specs for all windows without claiming a live probe", async () => {
    const specs = await mockBridge.getPanelSpecs();
    expect(specs.source).toBe("mock");
    expect(specs.data).toHaveLength(10);
    expect(specs.data.every((spec) => spec.liveProbe === false)).toBe(true);
    expect(specs.data.every((spec) => spec.source.includes("mock"))).toBe(true);
    expect(mockPanelSpecs().find((spec) => spec.kind === "draw")?.sharing).toBe("none");
  });
});

describe("permission mock and owner steps", () => {
  it("lists four TCC items in ADR order, all unknown/unprobed in the mock", () => {
    expect(REQUIRED_PERMISSION_ORDER).toEqual(["accessibility", "screenRecording", "microphone", "inputMonitoring"]);
    const mock = createMockBackendData();
    expect(mock.permissions.probed).toBe(false);
    expect(mock.permissions.simulated).toBe(true);
    expect(mock.permissions.items.map((item) => item.id)).toEqual([...REQUIRED_PERMISSION_ORDER]);
    expect(mock.permissions.items.every((item) => item.state === "unknown")).toBe(true);
    expect(mock.permissions.items.every((item) => item.probed === false)).toBe(true);
    expect(mock.permissions.driverExtension.probed).toBe(false);
    expect(mock.permissions.driverExtension.state).toBe("unknown");
    for (const id of REQUIRED_PERMISSION_ORDER) expect(OWNER_STEPS[id].length).toBeGreaterThan(10);
    expect(OWNER_STEPS.driverExtension).toContain("Driver Extensions");
  });
});

describe("Tauri bridge command mapping and structured results", () => {
  it("maps commands and returns live tauri payloads unchanged", async () => {
    const calls: string[] = [];
    const mock = createMockBackendData();
    const status = liveStatus();
    const helper = status.helper;
    const relay = status.relay;
    const invoke: TauriInvoke = async <T,>(command: string): Promise<T> => {
      calls.push(command);
      if (command === "backend_status") return status as T;
      if (command === "app_version") return mock.version as T;
      if (command === "helper_health") return helper as T;
      if (command === "relay_state") return relay as T;
      if (command === "permission_status") return { ...mock.permissions, simulated: false, probed: true } as T;
      if (command === "panel_specs") return mockPanelSpecs() as T;
      throw new Error(`unexpected ${command}`);
    };
    const bridge = createTauriBridge(invoke);
    expect(bridge.kind).toBe("tauri");

    const statusResult = await bridge.getStatus();
    expect(statusResult.source).toBe("tauri");
    expect(statusResult.error).toBeUndefined();
    expect(statusResult.data.simulated).toBe(false);
    expect(statusResult.data.liveProbe).toBe(true);
    expect(statusResult.data.helper.available).toBe(true);
    expect(statusResult.data.helper.liveProbe).toBe(true);
    expect(statusResult.data.relay.state).toBe("running");
    expect(statusResult.data.relay.safety?.requireConfirmation).toBe(true);

    const helperResult = await bridge.getHelperHealth();
    expect(helperResult.source).toBe("tauri");
    expect(helperResult.data).toEqual(helper);
    const relayResult = await bridge.getRelayState();
    expect(relayResult.source).toBe("tauri");
    expect(relayResult.data).toEqual(relay);
    expect(relayResult.data.bridge?.kind).toBe("vhid");
    expect(relayResult.data.taps?.complete).toBe(true);
    expect(relayResult.data.counters?.events).toBe(10);

    expect((await bridge.getVersion()).data.version).toBe("1.0.0");
    expect((await bridge.getPermissionStatus()).data.probed).toBe(true);
    expect((await bridge.getPanelSpecs()).data).toHaveLength(10);
    expect(calls).toEqual([
      "backend_status",
      "helper_health",
      "relay_state",
      "app_version",
      "permission_status",
      "panel_specs",
    ]);
  });

  it("preserves structured unavailable, timeout and malformed_reply probes without a bridge error", async () => {
    const cases = [
      { code: "unavailable", helper: unavailableHelper("unavailable"), relay: unavailableRelay("unavailable") },
      { code: "timeout", helper: unavailableHelper("timeout"), relay: unavailableRelay("timeout") },
      { code: "malformed_reply", helper: unavailableHelper("malformed_reply"), relay: unavailableRelay("malformed_reply") },
    ];
    for (const scenario of cases) {
      const bridge = createTauriBridge(async <T,>(command: string): Promise<T> => {
        if (command === "helper_health") return scenario.helper as T;
        if (command === "relay_state") return scenario.relay as T;
        throw new Error(`unexpected ${command}`);
      });
      const helper = await bridge.getHelperHealth();
      expect(helper.source).toBe("tauri");
      expect(helper.error).toBeUndefined();
      expect(helper.data.available).toBe(false);
      expect(helper.data.state).toBe("unavailable");
      expect(helper.data.code).toBe(scenario.code);
      expect(helper.data.simulated).toBe(false);
      expect(helper.data.liveProbe).toBe(true);

      const relay = await bridge.getRelayState();
      expect(relay.source).toBe("tauri");
      expect(relay.error).toBeUndefined();
      expect(relay.data.available).toBe(false);
      expect(relay.data.code).toBe(scenario.code);
      expect(relay.data.simulated).toBe(false);
      expect(relay.data.liveProbe).toBe(true);
    }
  });

  it("reports structured unavailable data on IPC rejection instead of mock data", async () => {
    const bridge = createTauriBridge(async () => {
      throw new Error("ipc unavailable");
    });
    const status = await bridge.getStatus();
    expect(status.source).toBe("tauri");
    expect(status.error).toContain("backend_status failed");
    expect(status.error).toContain("ipc unavailable");
    expect(status.data.simulated).toBe(false);
    expect(status.data.liveProbe).toBe(false);
    expect(status.data.backendWiring).toContain("backend_status command failed");
    expect(status.data.backendWiring).not.toContain("not implemented");
    expect(status.data.helper.state).toBe("unavailable");
    expect(status.data.helper.available).toBe(false);
    expect(status.data.helper.code).toBe("ipc_error");
    expect(status.data.helper.simulated).toBe(false);
    expect(status.data.helper.liveProbe).toBe(false);
    expect(status.data.relay.state).toBe("unavailable");
    expect(status.data.relay.available).toBe(false);
    expect(status.data.relay.code).toBe("ipc_error");
    expect(status.data.relay.simulated).toBe(false);
    expect(status.data.relay.liveProbe).toBe(false);
    expect(status.data.session.simulated).toBe(false);
    expect(status.data.session.state).toBe("blocked");
    expect(status.data.session.detail).toContain("backend_status command failed");
    expect(status.data.commands).toEqual([...TAURI_COMMANDS]);

    const helper = await bridge.getHelperHealth();
    expect(helper.source).toBe("tauri");
    expect(helper.error).toContain("helper_health failed");
    expect(helper.data.state).toBe("unavailable");
    expect(helper.data.code).toBe("ipc_error");
    expect(helper.data.simulated).toBe(false);

    const relay = await bridge.getRelayState();
    expect(relay.source).toBe("tauri");
    expect(relay.error).toContain("relay_state failed");
    expect(relay.data.state).toBe("unavailable");
    expect(relay.data.code).toBe("ipc_error");

    const permissions = await bridge.getPermissionStatus();
    expect(permissions.source).toBe("tauri");
    expect(permissions.data.probed).toBe(false);
    expect(permissions.data.simulated).toBe(false);
    expect(permissions.data.items.every((item) => item.probed === false)).toBe(true);
    expect(permissions.error).toContain("permission_status failed");

    const specs = await bridge.getPanelSpecs();
    expect(specs.source).toBe("tauri");
    expect(specs.data).toEqual([]);
    expect(specs.error).toContain("panel_specs failed");
  });

  it("uses mock bridge outside Tauri and injected invoke when supplied", async () => {
    expect(createBridge().kind).toBe("mock");
    const injected = createBridge(async <T,>(command: string): Promise<T> => {
      if (command !== "backend_status") throw new Error(`unexpected ${command}`);
      return liveStatus() as T;
    });
    expect(injected.kind).toBe("tauri");
    const result = await injected.getStatus();
    expect(result.source).toBe("tauri");
    expect(result.data.liveProbe).toBe(true);
  });
});

describe("Tauri panel window command mapping", () => {
  it("maps panel commands to allowlisted args and returns snapshots unchanged", async () => {
    const calls: Array<{ command: string; args?: Record<string, unknown> }> = [];
    const closed = createPanelSnapshot({ supported: true, platform: "macos" });
    const hudOpen = createPanelSnapshot({
      supported: true,
      platform: "macos",
      open: { hud: { visible: true } },
    });
    const invoke: TauriInvoke = async <T,>(
      command: string,
      args?: Record<string, unknown>,
    ): Promise<T> => {
      calls.push({ command, args });
      if (command === "panel_state") return closed as T;
      if (command === "open_panel") return hudOpen as T;
      if (command === "close_panel") return closed as T;
      if (command === "hide_panels") return closed as T;
      if (command === "set_panel_click_through") return hudOpen as T;
      throw new Error(`unexpected ${command}`);
    };
    const bridge = createTauriBridge(invoke);

    const initial = await bridge.getPanelState();
    expect(initial.source).toBe("tauri");
    expect(initial.data.openCount).toBe(0);
    expect(initial.data.supported).toBe(true);

    const opened = await bridge.openPanel("hud");
    expect(opened.data.openCount).toBe(1);
    const closedResult = await bridge.closePanel("draw");
    expect(closedResult.data.openCount).toBe(0);
    const hidden = await bridge.hidePanels();
    expect(hidden.data.visibleCount).toBe(0);
    const toggled = await bridge.setPanelClickThrough("point", false);
    expect(toggled.data.panels.find((panel) => panel.kind === "point")).toBeDefined();

    expect(calls).toEqual([
      { command: "panel_state", args: undefined },
      { command: "open_panel", args: { kind: "hud" } },
      { command: "close_panel", args: { kind: "draw" } },
      { command: "hide_panels", args: undefined },
      { command: "set_panel_click_through", args: { id: "point", clickThrough: false } },
    ]);
  });

  it("maps panel_monitors and optional monitor index into open_panel", async () => {
    const calls: Array<{ command: string; args?: Record<string, unknown> }> = [];
    const monitors = [
      {
        index: 0,
        name: "Built-in Display",
        width: 3024,
        height: 1964,
        scaleFactor: 2,
        position: { x: 0, y: 0 },
        primary: true,
      },
      {
        index: 1,
        name: "External",
        width: 2560,
        height: 1440,
        scaleFactor: 1,
        position: { x: 3024, y: 0 },
        primary: false,
      },
    ];
    const open = createPanelSnapshot({
      supported: true,
      platform: "macos",
      open: { draw: { visible: true } },
    });
    const bridge = createTauriBridge(async <T,>(
      command: string,
      args?: Record<string, unknown>,
    ): Promise<T> => {
      calls.push({ command, args });
      if (command === "panel_monitors") return monitors as T;
      if (command === "open_panel") return open as T;
      throw new Error(`unexpected ${command}`);
    });

    const list = await bridge.getPanelMonitors();
    expect(list.source).toBe("tauri");
    expect(list.data).toHaveLength(2);
    expect(list.data[0].primary).toBe(true);
    const opened = await bridge.openPanel("draw", 1);
    expect(opened.data.panels.find((panel) => panel.kind === "draw")?.open).toBe(true);
    expect(calls).toEqual([
      { command: "panel_monitors", args: undefined },
      { command: "open_panel", args: { kind: "draw", monitor: 1 } },
    ]);
  });

  it("returns structured unavailable panel state on IPC rejection instead of mock success", async () => {
    const bridge = createTauriBridge(async () => {
      throw new Error("ipc unavailable");
    });
    const state = await bridge.getPanelState();
    expect(state.source).toBe("tauri");
    expect(state.error).toContain("panel_state failed");
    expect(state.data.supported).toBe(false);
    expect(state.data.simulated).toBe(false);
    expect(state.data.liveProbe).toBe(false);
    expect(state.data.detail).toContain("panel window commands failed");
    expect(state.data.detail).toContain("ipc unavailable");
    expect(state.data.panels.every((panel) => !panel.open)).toBe(true);

    const opened = await bridge.openPanel("hud");
    expect(opened.error).toContain("open_panel failed");
    expect(opened.data.openCount).toBe(0);
    const toggled = await bridge.setPanelClickThrough("draw", true);
    expect(toggled.error).toContain("set_panel_click_through failed");
  });

  it("subscribes to panel://state events and unsubscribes through the injected listener", async () => {
    const listeners: Array<{ event: string; handler: (event: { payload: PanelSnapshot }) => void }> = [];
    let unlistened = 0;
    const listen = async <T,>(
      event: string,
      handler: (event: { payload: T }) => void,
    ): Promise<() => void> => {
      listeners.push({ event, handler: handler as (event: { payload: PanelSnapshot }) => void });
      return () => {
        unlistened += 1;
      };
    };
    const bridge = createTauriBridge(async () => {
      throw new Error("unused");
    }, listen);
    const received: PanelSnapshot[] = [];
    const unsubscribe = await bridge.subscribePanelState((snapshot) => received.push(snapshot));
    expect(listeners).toHaveLength(1);
    expect(listeners[0].event).toBe(PANEL_STATE_EVENT);
    const snapshot = createPanelSnapshot({
      supported: true,
      platform: "macos",
      open: { output: { visible: true } },
    });
    listeners[0].handler({ payload: snapshot });
    expect(received).toHaveLength(1);
    expect(received[0].visibleCount).toBe(1);
    unsubscribe();
    expect(unlistened).toBe(1);
  });

  it("treats a failing event listen as a no-op unlisten", async () => {
    const bridge = createTauriBridge(
      async () => {
        throw new Error("unused");
      },
      async () => {
        throw new Error("event listen denied");
      },
    );
    const unsubscribe = await bridge.subscribePanelState(() => {});
    expect(typeof unsubscribe).toBe("function");
    expect(() => unsubscribe()).not.toThrow();
  });

  it("mock bridge never claims panel windows were created", async () => {
    const state = await mockBridge.getPanelState();
    expect(state.source).toBe("mock");
    expect(state.data.simulated).toBe(true);
    expect(state.data.supported).toBe(false);
    expect(state.data.openCount).toBe(0);
    for (const action of [
      () => mockBridge.openPanel("hud" as PanelId),
      () => mockBridge.closePanel("draw" as PanelId),
      () => mockBridge.hidePanels(),
      () => mockBridge.setPanelClickThrough("point" as PanelId, false),
    ]) {
      const result = await action();
      expect(result.source).toBe("mock");
      expect(result.error).toContain("Web preview");
      expect(result.data.openCount).toBe(0);
      expect(result.data.supported).toBe(false);
    }
    const unsubscribe = await mockBridge.subscribePanelState(() => {});
    expect(typeof unsubscribe).toBe("function");
  });
});
