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
  type TauriInvoke,
} from "./bridge";

describe("mock bridge never claims live success", () => {
  it("marks every payload as simulated/mock and not connected", async () => {
    expect(mockBridge.kind).toBe("mock");
    const status = await mockBridge.getStatus();
    expect(status.source).toBe("mock");
    expect(status.data.simulated).toBe(true);
    expect(status.data.helper.state).toBe("notConnected");
    expect(status.data.helper.simulated).toBe(true);
    expect(status.data.relay.state).toBe("unconfigured");
    expect(status.data.relay.simulated).toBe(true);
    expect(status.data.session.simulated).toBe(true);
    expect(status.data.session.state).toBe("inactive");
    expect(status.data.backendWiring).toContain("not implemented");
    expect(status.data.commands).toEqual([...TAURI_COMMANDS]);

    const version = await mockBridge.getVersion();
    expect(version.data.tauriVersion).toContain("mock");
    const helper = await mockBridge.getHelperHealth();
    expect(helper.data.state).not.toBe("ok");
    const relay = await mockBridge.getRelayState();
    expect(relay.data.state).not.toBe("configured");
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

describe("Tauri bridge command mapping and fallback", () => {
  it("maps commands and returns tauri source on success", async () => {
    const calls: string[] = [];
    const mock = createMockBackendData();
    const invoke: TauriInvoke = async <T,>(command: string): Promise<T> => {
      calls.push(command);
      if (command === "backend_status") return mock.status as T;
      if (command === "app_version") return mock.version as T;
      if (command === "helper_health") return mock.helper as T;
      if (command === "relay_state") return mock.relay as T;
      if (command === "permission_status") return { ...mock.permissions, simulated: false, probed: true } as T;
      if (command === "panel_specs") return mockPanelSpecs() as T;
      throw new Error(`unexpected ${command}`);
    };
    const bridge = createTauriBridge(invoke);
    expect(bridge.kind).toBe("tauri");
    expect((await bridge.getStatus()).source).toBe("tauri");
    expect((await bridge.getVersion()).data.version).toBe("1.0.0");
    expect((await bridge.getHelperHealth()).source).toBe("tauri");
    expect((await bridge.getRelayState()).source).toBe("tauri");
    expect((await bridge.getPermissionStatus()).data.probed).toBe(true);
    expect((await bridge.getPanelSpecs()).data).toHaveLength(10);
    expect(calls).toEqual([
      "backend_status",
      "app_version",
      "helper_health",
      "relay_state",
      "permission_status",
      "panel_specs",
    ]);
  });

  it("falls back to clearly marked mock data when an invoke rejects", async () => {
    const bridge = createTauriBridge(async () => {
      throw new Error("ipc unavailable");
    });
    const result = await bridge.getStatus();
    expect(result.source).toBe("mock");
    expect(result.error).toContain("backend_status failed");
    expect(result.error).toContain("ipc unavailable");
    expect(result.data.simulated).toBe(true);
    expect(result.data.helper.state).toBe("notConnected");
    const permissions = await bridge.getPermissionStatus();
    expect(permissions.source).toBe("mock");
    expect(permissions.data.probed).toBe(false);
    expect(permissions.error).toContain("permission_status failed");
  });

  it("uses mock bridge outside Tauri and injected invoke when supplied", async () => {
    expect(createBridge().kind).toBe("mock");
    const injected = createBridge(async <T,>(command: string): Promise<T> => {
      if (command !== "backend_status") throw new Error(`unexpected ${command}`);
      return createMockBackendData().status as T;
    });
    expect(injected.kind).toBe("tauri");
    const result = await injected.getStatus();
    expect(result.source).toBe("tauri");
  });
});
