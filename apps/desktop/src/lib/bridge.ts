// Typed bridge between the React shell and Tauri Rust commands.
// Backend commands are stubbed/in-memory in this shell: every payload carries
// `simulated`/`detail`/`source` so the UI never claims a live helper/relay success.

import {
  type BridgeData,
  type DesktopBridge,
  type TauriInvoke,
} from "./bridgeTypes";
import {
  createMockBackendData,
  mockBridge,
  mockPanelSpecs,
} from "./bridgeMock";

export * from "./bridgeTypes";
export { createMockBackendData, mockBridge, mockPanelSpecs } from "./bridgeMock";

async function defaultInvoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  const api = await import("@tauri-apps/api/core");
  return api.invoke<T>(command, args);
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function createTauriBridge(invokeFn: TauriInvoke): DesktopBridge {
  async function call<T>(command: string, fallback: () => T): Promise<BridgeData<T>> {
    try {
      const data = await invokeFn<T>(command);
      return { data, source: "tauri" };
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      return { data: fallback(), source: "mock", error: `${command} failed: ${message}` };
    }
  }
  return {
    kind: "tauri",
    getStatus: () => call("backend_status", () => createMockBackendData().status),
    getVersion: () => call("app_version", () => createMockBackendData().version),
    getHelperHealth: () => call("helper_health", () => createMockBackendData().helper),
    getRelayState: () => call("relay_state", () => createMockBackendData().relay),
    getPermissionStatus: () => call("permission_status", () => createMockBackendData().permissions),
    getPanelSpecs: () => call("panel_specs", () => mockPanelSpecs()),
  };
}

export function createBridge(invokeFn?: TauriInvoke): DesktopBridge {
  if (invokeFn) return createTauriBridge(invokeFn);
  if (isTauriRuntime()) return createTauriBridge(defaultInvoke);
  return mockBridge;
}
