// Typed bridge between the React shell and Tauri Rust commands.
// Tauri commands return real (live-or-unavailable) probe payloads with
// `simulated: false` / `liveProbe: true`; only the web preview (`mockBridge`)
// uses simulated mock data. If a Tauri IPC call rejects, we surface a clearly
// structured unavailable payload + error instead of substituting mock data.

import {
  OWNER_STEPS,
  REQUIRED_PERMISSION_ORDER,
  TAURI_COMMANDS,
  type BackendStatus,
  type BridgeData,
  type DesktopBridge,
  type HelperHealth,
  type PermissionId,
  type PermissionStatus,
  type RelayState,
  type TauriInvoke,
  type TauriListen,
} from "./bridgeTypes";
import { createMockBackendData, mockBridge, mockPanelSpecs } from "./bridgeMock";
import {
  PANEL_STATE_EVENT,
  createUnavailablePanelSnapshot,
  type PanelId,
  type PanelSnapshot,
} from "./panelWindows";

export * from "./bridgeTypes";
export { createMockBackendData, mockBridge, mockPanelSpecs } from "./bridgeMock";

async function defaultInvoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  const api = await import("@tauri-apps/api/core");
  return api.invoke<T>(command, args);
}

async function defaultListen<T>(
  event: string,
  handler: (event: { payload: T }) => void,
): Promise<() => void> {
  const api = await import("@tauri-apps/api/event");
  return api.listen<T>(event, handler);
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function ipcUnavailableHelper(message: string): HelperHealth {
  return {
    state: "unavailable",
    available: false,
    code: "ipc_error",
    simulated: false,
    liveProbe: false,
    detail: `Tauri helper_health command failed: ${message}`,
    socketPath: "",
  };
}

function ipcUnavailableRelay(message: string): RelayState {
  return {
    state: "unavailable",
    available: false,
    code: "ipc_error",
    simulated: false,
    liveProbe: false,
    detail: `Tauri relay_state command failed: ${message}`,
    socketPath: "",
  };
}

function ipcUnavailableStatus(message: string): BackendStatus {
  return {
    appName: "goldendive",
    version: "unavailable",
    buildProfile: "unknown",
    platform: "unavailable",
    arch: "unavailable",
    simulated: false,
    liveProbe: false,
    backendWiring: `Tauri backend_status command failed: ${message}. No live state is reported.`,
    session: {
      state: "inactive",
      simulated: true,
      detail: "No live session. The UI blocks session/frame capture until explicit onboarding consent; backend session wiring is pending.",
    },
    helper: ipcUnavailableHelper(message),
    relay: ipcUnavailableRelay(message),
    commands: [...TAURI_COMMANDS],
  };
}

function ipcUnavailablePermissions(message: string): PermissionStatus {
  const labels: Record<PermissionId, string> = {
    accessibility: "Accessibility",
    screenRecording: "Screen Recording",
    microphone: "Microphone",
    inputMonitoring: "Input Monitoring",
  };
  return {
    platform: "unavailable",
    probed: false,
    checkedAtMs: null,
    simulated: false,
    items: REQUIRED_PERMISSION_ORDER.map((id) => ({
      id,
      label: labels[id],
      state: "unknown",
      probed: false,
      method: "unavailable (IPC error)",
      detail: `Tauri permission_status command failed: ${message}`,
      ownerStep: OWNER_STEPS[id],
    })),
    driverExtension: {
      state: "unknown",
      detectedPaths: [],
      probed: false,
      detail: `Tauri permission_status command failed: ${message}`,
      approvalNote: OWNER_STEPS.driverExtension,
    },
    note: `Tauri permission_status command failed: ${message}. No OS preflight result is claimed.`,
  };
}

export function createTauriBridge(
  invokeFn: TauriInvoke,
  listenFn?: TauriListen,
): DesktopBridge {
  async function call<T>(
    command: string,
    unavailable: (message: string) => T,
    args?: Record<string, unknown>,
  ): Promise<BridgeData<T>> {
    try {
      const data = args === undefined ? await invokeFn<T>(command) : await invokeFn<T>(command, args);
      return { data, source: "tauri" };
    } catch (error) {
      const message = errorMessage(error);
      return { data: unavailable(message), source: "tauri", error: `${command} failed: ${message}` };
    }
  }
  const unavailablePanels = (message: string) => createUnavailablePanelSnapshot(message);
  return {
    kind: "tauri",
    getStatus: () => call("backend_status", (message) => ipcUnavailableStatus(message)),
    getVersion: () =>
      call("app_version", (message) => ({
        name: "goldendive",
        version: "unavailable",
        tauriVersion: `unavailable (IPC error: ${message})`,
        buildProfile: "unknown",
      })),
    getHelperHealth: () => call("helper_health", (message) => ipcUnavailableHelper(message)),
    getRelayState: () => call("relay_state", (message) => ipcUnavailableRelay(message)),
    getPermissionStatus: () => call("permission_status", (message) => ipcUnavailablePermissions(message)),
    // Returning an empty list makes the UI fall back to the explicitly labelled
    // frontend mirror rather than claiming a Tauri gd-desktop spec result.
    getPanelSpecs: () => call("panel_specs", () => []),
    getPanelState: () => call("panel_state", unavailablePanels),
    openPanel: (kind: PanelId) => call("open_panel", unavailablePanels, { kind }),
    closePanel: (kind: PanelId) => call("close_panel", unavailablePanels, { kind }),
    hidePanels: () => call("hide_panels", unavailablePanels),
    setPanelClickThrough: (kind: PanelId, clickThrough: boolean) =>
      call("set_panel_click_through", unavailablePanels, { id: kind, clickThrough }),
    subscribePanelState: async (handler: (snapshot: PanelSnapshot) => void) => {
      const listen = listenFn ?? defaultListen;
      try {
        return await listen<PanelSnapshot>(PANEL_STATE_EVENT, (event) => handler(event.payload));
      } catch {
        // Missing capability / non-Tauri runtime: commands still return snapshots.
        return () => {};
      }
    },
  };
}

export function createBridge(invokeFn?: TauriInvoke): DesktopBridge {
  if (invokeFn) return createTauriBridge(invokeFn);
  if (isTauriRuntime()) return createTauriBridge(defaultInvoke);
  return mockBridge;
}
