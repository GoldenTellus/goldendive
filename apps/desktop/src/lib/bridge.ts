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
  helperLifecycleUnavailable,
  type HelperLifecycleStatus,
} from "./helperLifecycle";
import {
  providerConfigUnavailable,
  type ProviderConfigInput,
  type ProviderConfigView,
} from "./providerConfig";
import {
  consentStatusUnavailable,
  type ConsentStatusView,
} from "./consent";
import {
  memoryActionUnavailable,
  memorySettingsUnavailable,
  type MemoryActionView,
  type MemorySettingsView,
} from "./memorySettings";
import {
  traceSettingsUnavailable,
  type TraceSettingsView,
} from "./traceSettings";
import {
  skillsSettingsUnavailable,
  type SkillDetailView,
  type SkillsSettingsView,
} from "./skillsSettings";
import {
  connectedAgentsUnavailable,
  type ConnectedAgentsView,
} from "./connectedAgents";
import type { DiagnosticsExportView } from "./diagnosticsExport";
import {
  browserSettingsUnavailable,
  type BrowserSettingsView,
} from "./browserSettings";
import {
  PANEL_STATE_EVENT,
  createUnavailablePanelSnapshot,
  type PanelId,
  type PanelMonitor,
  type PanelSnapshot,
} from "./panelWindows";
import {
  SESSION_HISTORY_LIMIT,
  SESSION_STATE_EVENT,
  SESSION_STEP_EVENT,
  type PendingApproval,
  type SessionHistory,
  type SessionRunStatus,
  type SessionStateEvent,
  type SessionStepEvent,
  type SessionTask,
  type StopTaskResult,
  type SubmitTaskInput,
} from "./session";
import { createMockSessionStatus } from "./sessionMock";
import {
  VOICE_EVENT_NAME,
  createEmptyVoiceDispatchView,
  voiceOutcomeUnavailable,
  voiceStatusUnavailable,
  type VoiceDispatchMode,
  type VoiceDispatchView,
  type VoiceEventView,
  type VoiceOutcomeView,
  type VoiceStartRequest,
  type VoiceStatusView,
  type VoiceTurnView,
} from "./voiceRuntime";

export * from "./bridgeTypes";
export { createMockBackendData, createMockHelperLifecycleStatus, mockBridge, mockPanelSpecs } from "./bridgeMock";
export {
  HELPER_TCC_NOTE,
  createMockHelperLifecycle,
  helperCanStart,
  helperCanStop,
  helperLifecycleLabel,
  helperLifecycleTone,
  helperLifecycleUnavailable,
  type HelperLifecycleStatus,
  type HelperPreflight,
} from "./helperLifecycle";
export {
  MOCK_PROVIDER_CONFIG_DETAIL,
  PROVIDER_CONFIG_NOTE,
  createMockProviderConfigView,
  draftToProviderConfigInput,
  providerConfigToDraft,
  providerConfigUnavailable,
  type ProviderConfigInput,
  type ProviderConfigView,
  type ProviderDraftEntry,
  type ProviderEntry,
} from "./providerConfig";
export {
  createMockSessionHistory,
  createMockSessionPanelState,
  createMockSessionStatus,
} from "./sessionMock";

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

interface NormalizedIpcError {
  message: string;
  code?: string;
  status?: number;
}

function normalizeError(error: unknown): NormalizedIpcError {
  if (error instanceof Error) {
    const extra = error as Error & { code?: unknown; status?: unknown };
    return {
      message: error.message,
      code: typeof extra.code === "string" ? extra.code : undefined,
      status: typeof extra.status === "number" ? extra.status : undefined,
    };
  }
  if (typeof error === "object" && error !== null) {
    const obj = error as { message?: unknown; code?: unknown; status?: unknown };
    const message =
      typeof obj.message === "string" ? obj.message : JSON.stringify(error) ?? "unknown IPC error";
    return {
      message,
      code: typeof obj.code === "string" ? obj.code : undefined,
      status: typeof obj.status === "number" ? obj.status : undefined,
    };
  }
  if (typeof error === "string") {
    try {
      const parsed = JSON.parse(error) as { message?: unknown; code?: unknown; status?: unknown };
      if (parsed && typeof parsed === "object" && typeof parsed.message === "string") {
        return {
          message: parsed.message,
          code: typeof parsed.code === "string" ? parsed.code : undefined,
          status: typeof parsed.status === "number" ? parsed.status : undefined,
        };
      }
    } catch {
      // Plain string error; fall through.
    }
    return { message: error };
  }
  return { message: String(error) };
}

function errorMessage(error: unknown): string {
  return normalizeError(error).message;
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
      state: "blocked",
      simulated: false,
      detail: `Tauri backend_status command failed: ${message}. No live session state is claimed.`,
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

function unavailableSessionStatus(message: string): SessionRunStatus {
  const base = createMockSessionStatus();
  const detail = `Tauri session_status command failed: ${message}. No live session state is reported.`;
  return {
    ...base,
    state: "unavailable",
    simulated: false,
    liveProbe: false,
    helper: {
      state: "unavailable",
      available: false,
      code: "ipc_error",
      simulated: false,
      liveProbe: false,
      detail,
      socketPath: "",
    },
    socketPath: "",
    helperAvailable: false,
    activeTaskId: null,
    activeStatus: null,
    pendingApproval: null,
    queue: {
      ...base.queue,
      active: 0,
      waitingApproval: 0,
      historyCount: 0,
      detail: "session command failed (IPC error); no queue state is reported",
    },
    approval: { pending: false, count: 0, approvalId: null, name: null },
    historyCount: 0,
    detail,
    limitations: [detail],
  };
}

function unavailableSessionHistory(): SessionHistory {
  return { entries: [], limit: SESSION_HISTORY_LIMIT, count: 0, simulated: false };
}

function voiceStartArgs(input?: VoiceStartRequest): Record<string, unknown> | undefined {
  if (input === undefined) return undefined;
  const request: Record<string, unknown> = {};
  if (input.mode !== undefined) request.mode = input.mode;
  if (input.language !== undefined) request.language = input.language;
  if (input.ttsVoice !== undefined) request.ttsVoice = input.ttsVoice;
  return { request };
}

function voiceDispatchArgs(
  mode?: VoiceDispatchMode,
  apps?: string[],
  turnIds?: number[],
): Record<string, unknown> | undefined {
  const args: Record<string, unknown> = {};
  if (mode !== undefined) args.mode = mode;
  if (apps !== undefined) args.apps = apps;
  if (turnIds !== undefined) args.turnIds = turnIds;
  return Object.keys(args).length > 0 ? args : undefined;
}

function submitArgs(input: SubmitTaskInput): Record<string, unknown> {
  const args: Record<string, unknown> = { instruction: input.instruction };
  if (input.apps !== undefined) args.apps = input.apps;
  if (input.mode !== undefined) args.mode = input.mode;
  if (input.maxTurns !== undefined) args.maxTurns = input.maxTurns;
  if (input.maxSeconds !== undefined) args.maxSeconds = input.maxSeconds;
  if (input.approve !== undefined) args.approve = input.approve;
  if (input.approvalSeconds !== undefined) args.approvalSeconds = input.approvalSeconds;
  if (input.driveConsent !== undefined) args.driveConsent = input.driveConsent;
  return args;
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
  async function sessionCall<T>(
    command: string,
    unavailable: (message: string) => T,
    args?: Record<string, unknown>,
  ): Promise<BridgeData<T>> {
    try {
      const data = args === undefined ? await invokeFn<T>(command) : await invokeFn<T>(command, args);
      return { data, source: "tauri" };
    } catch (error) {
      const info = normalizeError(error);
      return {
        data: unavailable(info.message),
        source: "tauri",
        error: `${command} failed: ${info.message}`,
        errorCode: info.code,
        errorStatus: info.status,
      };
    }
  }
  async function lifecycleCall<T>(
    command: string,
    unavailable: (message: string) => T,
    args?: Record<string, unknown>,
  ): Promise<BridgeData<T>> {
    const result = await sessionCall(command, unavailable, args);
    if (result.error && !result.errorCode) {
      result.errorCode = "ipc_error";
    }
    return result;
  }
  async function memorySettingsCall<T>(
    command: string,
    unavailable: (message: string, code?: string, command?: string) => T,
    args?: Record<string, unknown>,
  ): Promise<BridgeData<T>> {
    try {
      const data =
        args === undefined
          ? await invokeFn<T>(command)
          : await invokeFn<T>(command, args);
      return { data, source: "tauri" };
    } catch (error) {
      const info = normalizeError(error);
      return {
        data: unavailable(info.message, info.code ?? "ipc_error", command),
        source: "tauri",
        error: `${command} failed: ${info.message}`,
        errorCode: info.code,
        errorStatus: info.status,
      };
    }
  }
  async function connectedAgentsCall(
    command: string,
  ): Promise<BridgeData<ConnectedAgentsView>> {
    try {
      const data = await invokeFn<ConnectedAgentsView>(command);
      return { data, source: "tauri" };
    } catch (error) {
      const info = normalizeError(error);
      return {
        data: connectedAgentsUnavailable(info.message, info.code ?? "ipc_error", command),
        source: "tauri",
        error: `${command} failed: ${info.message}`,
        errorCode: info.code,
        errorStatus: info.status,
      };
    }
  }
  async function skillsSettingsCall(
    command: string,
    args?: Record<string, unknown>,
  ): Promise<BridgeData<SkillsSettingsView>> {
    try {
      const data =
        args === undefined
          ? await invokeFn<SkillsSettingsView>(command)
          : await invokeFn<SkillsSettingsView>(command, args);
      return { data, source: "tauri" };
    } catch (error) {
      const info = normalizeError(error);
      return {
        data: skillsSettingsUnavailable(info.message, info.code ?? "ipc_error", command),
        source: "tauri",
        error: `${command} failed: ${info.message}`,
        errorCode: info.code,
        errorStatus: info.status,
      };
    }
  }
  async function diagnosticsExportCall(summary: string): Promise<BridgeData<DiagnosticsExportView | null>> {
    try {
      const data = await invokeFn<DiagnosticsExportView>("diagnostics_export", { summary });
      return { data, source: "tauri" };
    } catch (error) {
      const info = normalizeError(error);
      return {
        data: null,
        source: "tauri",
        error: `diagnostics_export failed: ${info.message}`,
        errorCode: info.code,
        errorStatus: info.status,
      };
    }
  }
  async function skillReadCall(id: string): Promise<BridgeData<SkillDetailView | null>> {
    try {
      const data = await invokeFn<SkillDetailView>("skills_settings_read", { id });
      return { data, source: "tauri" };
    } catch (error) {
      const info = normalizeError(error);
      return {
        data: null,
        source: "tauri",
        error: `skills_settings_read failed: ${info.message}`,
        errorCode: info.code,
        errorStatus: info.status,
      };
    }
  }
  async function browserSettingsCall(
    command: string,
    args?: Record<string, unknown>,
  ): Promise<BridgeData<BrowserSettingsView>> {
    try {
      const data =
        args === undefined
          ? await invokeFn<BrowserSettingsView>(command)
          : await invokeFn<BrowserSettingsView>(command, args);
      return { data, source: "tauri" };
    } catch (error) {
      const info = normalizeError(error);
      return {
        data: browserSettingsUnavailable(info.message, info.code ?? "ipc_error", command),
        source: "tauri",
        error: `${command} failed: ${info.message}`,
        errorCode: info.code,
        errorStatus: info.status,
      };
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
    getPanelMonitors: () => call<PanelMonitor[]>("panel_monitors", () => []),
    openPanel: (kind: PanelId, monitor?: number) =>
      call("open_panel", unavailablePanels, monitor === undefined ? { kind } : { kind, monitor }),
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
    getSessionStatus: () =>
      sessionCall("session_status", (message) => unavailableSessionStatus(message)),
    submitTask: (input: SubmitTaskInput) =>
      sessionCall<SessionTask | null>("submit_task", () => null, submitArgs(input)),
    approveTask: (approvalId: string, approved: boolean) =>
      sessionCall<SessionTask | null>("approve_task", () => null, { approvalId, approved }),
    stopTask: (taskId?: string) =>
      sessionCall<StopTaskResult | null>(
        "stop_task",
        () => null,
        taskId === undefined ? undefined : { taskId },
      ),
    getTaskStatus: (taskId?: string) =>
      sessionCall<SessionTask | null>(
        "task_status",
        () => null,
        taskId === undefined ? undefined : { taskId },
      ),
    getTaskHistory: () => sessionCall("task_history", () => unavailableSessionHistory()),
    listPendingApproval: () =>
      sessionCall<PendingApproval | null>("list_pending_approval", () => null),
    subscribeSessionState: async (handler: (event: SessionStateEvent) => void) => {
      const listen = listenFn ?? defaultListen;
      try {
        return await listen<SessionStateEvent>(SESSION_STATE_EVENT, (event) => handler(event.payload));
      } catch {
        // Missing capability / non-Tauri runtime: commands still return state.
        return () => {};
      }
    },
    subscribeSessionStep: async (handler: (event: SessionStepEvent) => void) => {
      const listen = listenFn ?? defaultListen;
      try {
        return await listen<SessionStepEvent>(SESSION_STEP_EVENT, (event) => handler(event.payload));
      } catch {
        // Missing capability / non-Tauri runtime: commands still return state.
        return () => {};
      }
    },
    getHelperStatus: () =>
      lifecycleCall<HelperLifecycleStatus>("helper_status", (message) =>
        helperLifecycleUnavailable(message, "ipc_error", "helper_status"),
      ),
    startHelper: (socketPath?: string) =>
      lifecycleCall<HelperLifecycleStatus>(
        "helper_start",
        (message) => helperLifecycleUnavailable(message, "ipc_error", "helper_start"),
        socketPath === undefined ? undefined : { socketPath },
      ),
    stopHelper: () =>
      lifecycleCall<HelperLifecycleStatus>("helper_stop", (message) =>
        helperLifecycleUnavailable(message, "ipc_error", "helper_stop"),
      ),
    getProviderConfig: () =>
      lifecycleCall<ProviderConfigView>("provider_config_get", (message) =>
        providerConfigUnavailable(message, "ipc_error", "provider_config_get"),
      ),
    saveProviderConfig: (input: ProviderConfigInput) =>
      lifecycleCall<ProviderConfigView>(
        "provider_config_save",
        (message) => providerConfigUnavailable(message, "ipc_error", "provider_config_save"),
        { input },
      ),
    getConsentStatus: () =>
      lifecycleCall<ConsentStatusView>("consent_status", (message) =>
        consentStatusUnavailable(message, "ipc_error", "consent_status"),
      ),
    recordConsent: (recipients: string[], disclosureVersion: number) =>
      lifecycleCall<ConsentStatusView>(
        "consent_record",
        (message) => consentStatusUnavailable(message, "ipc_error", "consent_record"),
        { recipients, disclosureVersion },
      ),
    revokeConsent: () =>
      lifecycleCall<ConsentStatusView>("consent_revoke", (message) =>
        consentStatusUnavailable(message, "ipc_error", "consent_revoke"),
      ),
    getMemorySettings: () =>
      memorySettingsCall<MemorySettingsView>("memory_settings_get", memorySettingsUnavailable),
    gcMemory: () =>
      memorySettingsCall<MemoryActionView>("memory_settings_gc", memoryActionUnavailable),
    clearMemory: (confirm: boolean) =>
      memorySettingsCall<MemoryActionView>(
        "memory_settings_clear",
        memoryActionUnavailable,
        { confirm },
      ),
    getTraceSettings: (limit?: number) =>
      lifecycleCall<TraceSettingsView>(
        "traces_settings_get",
        (message) => traceSettingsUnavailable(message, "ipc_error", "traces_settings_get"),
        limit === undefined ? undefined : { limit },
      ),
    getConnectedAgents: () => connectedAgentsCall("connected_agents_get"),
    exportDiagnostics: (summary: string) => diagnosticsExportCall(summary),
    getSkillsSettings: () => skillsSettingsCall("skills_settings_get"),
    readSkill: (id: string) => skillReadCall(id),
    getBrowserSettings: () => browserSettingsCall("browser_settings_get"),
    setBrowserEnabled: (browser: string, enabled: boolean) =>
      browserSettingsCall("browser_settings_set", { browser, enabled }),
    ackBrowserFirstUse: () => browserSettingsCall("browser_settings_ack"),
    setBrowserMcpGrant: (granted: boolean) =>
      browserSettingsCall("browser_settings_mcp_grant", { granted }),
    voiceStatus: () =>
      lifecycleCall<VoiceStatusView>("voice_status", (message) =>
        voiceStatusUnavailable(message, "ipc_error", "voice_status"),
      ),
    voiceStart: (input?: VoiceStartRequest) =>
      lifecycleCall<VoiceOutcomeView>(
        "voice_start",
        (message) => voiceOutcomeUnavailable(message, "ipc_error", "voice_start"),
        voiceStartArgs(input),
      ),
    voicePoll: () =>
      lifecycleCall<VoiceOutcomeView>("voice_poll", (message) =>
        voiceOutcomeUnavailable(message, "ipc_error", "voice_poll"),
      ),
    voiceStop: () =>
      lifecycleCall<VoiceOutcomeView>("voice_stop", (message) =>
        voiceOutcomeUnavailable(message, "ipc_error", "voice_stop"),
      ),
    voiceCancel: () =>
      lifecycleCall<VoiceOutcomeView>("voice_cancel", (message) =>
        voiceOutcomeUnavailable(message, "ipc_error", "voice_cancel"),
      ),
    voicePtt: (pressed: boolean) =>
      lifecycleCall<VoiceOutcomeView>(
        "voice_ptt",
        (message) => voiceOutcomeUnavailable(message, "ipc_error", "voice_ptt"),
        { pressed },
      ),
    voiceSpeak: (text: string) =>
      lifecycleCall<VoiceOutcomeView>(
        "voice_speak",
        (message) => voiceOutcomeUnavailable(message, "ipc_error", "voice_speak"),
        { text },
      ),
    voiceTakeTurns: () =>
      lifecycleCall<VoiceTurnView[]>("voice_take_turns", () => []),
    voiceDispatchTurns: (
      mode?: VoiceDispatchMode,
      apps?: string[],
      turnIds?: number[],
    ) =>
      lifecycleCall<VoiceDispatchView>(
        "voice_dispatch_turns",
        () => createEmptyVoiceDispatchView(mode ?? "dry-run"),
        voiceDispatchArgs(mode, apps, turnIds),
      ),
    subscribeVoiceEvent: async (handler: (event: VoiceEventView) => void) => {
      const listen = listenFn ?? defaultListen;
      try {
        return await listen<VoiceEventView>(VOICE_EVENT_NAME, (event) => handler(event.payload));
      } catch {
        // Missing capability / non-Tauri runtime: command outcomes still carry events.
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
