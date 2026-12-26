// Explicit mock bridge data for the web preview and tests only. Tauri IPC
// failures are reported as structured unavailable data by bridge.ts.

import {
  PANEL_SPECS,
  WINDOW_KINDS,
  sharingProbeInfo,
} from "./panels";
import {
  MOCK_PANEL_DETAIL,
  createMockPanelSnapshot,
  type PanelSnapshot,
} from "./panelWindows";
import {
  MOCK_DETAIL,
  OWNER_STEPS,
  REQUIRED_PERMISSION_ORDER,
  TAURI_COMMANDS,
  type AppVersionInfo,
  type BackendStatus,
  type DesktopBridge,
  type HelperHealth,
  type PanelSpecDto,
  type PermissionId,
  type PermissionItem,
  type PermissionStatus,
  type RelayState,
} from "./bridgeTypes";
import {
  createMockHelperLifecycle,
  MOCK_HELPER_LIFECYCLE_DETAIL,
} from "./helperLifecycle";
import {
  createMockProviderConfigView,
  MOCK_PROVIDER_CONFIG_DETAIL,
} from "./providerConfig";
import {
  MOCK_CONSENT_DETAIL,
  consentStatusUnavailable,
  type ConsentStatusView,
} from "./consent";
import {
  MOCK_MEMORY_SETTINGS_DETAIL,
  memoryActionUnavailable,
  memorySettingsUnavailable,
} from "./memorySettings";
import {
  MOCK_TRACE_SETTINGS_DETAIL,
  traceSettingsUnavailable,
} from "./traceSettings";
import {
  MOCK_SKILLS_SETTINGS_DETAIL,
  skillsSettingsUnavailable,
} from "./skillsSettings";
import {
  MOCK_CONNECTED_AGENTS_DETAIL,
  connectedAgentsUnavailable,
} from "./connectedAgents";
import { MOCK_DIAGNOSTICS_EXPORT_DETAIL } from "./diagnosticsExport";
import {
  MOCK_BROWSER_SETTINGS_DETAIL,
  browserSettingsUnavailable,
} from "./browserSettings";
import { MOCK_SESSION_DETAIL } from "./session";
import { createMockSessionHistory, createMockSessionStatus } from "./sessionMock";
import {
  MOCK_VOICE_DETAIL,
  createEmptyVoiceDispatchView,
  createMockVoiceStatus,
  voiceOutcomeUnavailable,
} from "./voiceRuntime";

export function createMockBackendData(): {
  status: BackendStatus;
  version: AppVersionInfo;
  helper: HelperHealth;
  relay: RelayState;
  permissions: PermissionStatus;
  specs: PanelSpecDto[];
  panels: PanelSnapshot;
} {
  const helper: HelperHealth = {
    state: "notConnected",
    available: false,
    code: "mock",
    simulated: true,
    liveProbe: false,
    detail: `${MOCK_DETAIL} Helper health is not connected.`,
    socketPath: "",
  };
  const relay: RelayState = {
    state: "unconfigured",
    available: false,
    code: "mock",
    simulated: true,
    liveProbe: false,
    detail: `${MOCK_DETAIL} Relay state is unconfigured.`,
    socketPath: "",
  };
  const status: BackendStatus = {
    appName: "goldendive",
    version: "1.0.0",
    buildProfile: "mock-preview",
    platform: "web",
    arch: "n/a",
    simulated: true,
    liveProbe: false,
    backendWiring: MOCK_DETAIL,
    session: {
      state: "inactive",
      simulated: true,
      detail: MOCK_SESSION_DETAIL,
    },
    helper,
    relay,
    commands: [...TAURI_COMMANDS],
  };
  const permissions: PermissionStatus = {
    platform: "web",
    probed: false,
    checkedAtMs: null,
    simulated: true,
    items: REQUIRED_PERMISSION_ORDER.map((id) => mockPermissionItem(id)),
    driverExtension: {
      state: "unknown",
      detectedPaths: [],
      probed: false,
      detail: "Web preview mock: driver extension state is not probed.",
      approvalNote: OWNER_STEPS.driverExtension,
    },
    note: "Web preview mock: OS permission preflight runs only in the Tauri macOS shell.",
  };
  return {
    status,
    version: {
      name: "goldendive",
      version: "1.0.0",
      tauriVersion: "mock (web preview; Tauri runtime unavailable)",
      buildProfile: "mock-preview",
    },
    helper,
    relay,
    permissions,
    specs: mockPanelSpecs(),
    panels: createMockPanelSnapshot(),
  };
}

function mockPermissionItem(id: PermissionId): PermissionItem {
  const meta: Record<PermissionId, { label: string; method: string }> = {
    accessibility: { label: "Accessibility", method: "AXIsProcessTrusted()" },
    screenRecording: { label: "Screen Recording", method: "CGPreflightScreenCaptureAccess()" },
    microphone: { label: "Microphone", method: "AVCaptureDevice.authorizationStatus(.audio)" },
    inputMonitoring: { label: "Input Monitoring", method: "CGPreflightListenEventAccess()" },
  };
  return {
    id,
    label: meta[id].label,
    state: "unknown",
    probed: false,
    method: `${meta[id].method} — unavailable in web preview`,
    detail: "Not probed: run the Tauri shell on macOS for read-only OS preflight.",
    ownerStep: OWNER_STEPS[id],
  };
}

export function createMockHelperLifecycleStatus() {
  return createMockHelperLifecycle(createMockBackendData().helper);
}

export function mockPanelSpecs(): PanelSpecDto[] {
  return WINDOW_KINDS.map((kind) => {
    const spec = PANEL_SPECS[kind];
    const probe = sharingProbeInfo(kind);
    return {
      kind,
      level: spec.level,
      nonactivating: spec.nonactivating,
      clickThrough: spec.clickThrough,
      keyPolicy: spec.keyPolicy,
      sharing: spec.sharing,
      source: "frontend mirror (mock fallback)",
      liveProbe: false,
      note: `${probe.note} Backend unavailable; mirrored from gd-desktop spec.`,
    };
  });
}

export const mockBridge: DesktopBridge = {
  kind: "mock",
  async getStatus() {
    return { data: createMockBackendData().status, source: "mock" };
  },
  async getVersion() {
    return { data: createMockBackendData().version, source: "mock" };
  },
  async getHelperHealth() {
    return { data: createMockBackendData().helper, source: "mock" };
  },
  async getRelayState() {
    return { data: createMockBackendData().relay, source: "mock" };
  },
  async getPermissionStatus() {
    return { data: createMockBackendData().permissions, source: "mock" };
  },
  async getPanelSpecs() {
    return { data: mockPanelSpecs(), source: "mock" };
  },
  async getPanelState() {
    return { data: createMockPanelSnapshot(), source: "mock" };
  },
  async getPanelMonitors() {
    return { data: [], source: "mock", error: MOCK_PANEL_DETAIL };
  },
  async openPanel() {
    return { data: createMockPanelSnapshot(), source: "mock", error: MOCK_PANEL_DETAIL };
  },
  async closePanel() {
    return { data: createMockPanelSnapshot(), source: "mock", error: MOCK_PANEL_DETAIL };
  },
  async hidePanels() {
    return { data: createMockPanelSnapshot(), source: "mock", error: MOCK_PANEL_DETAIL };
  },
  async setPanelClickThrough() {
    return { data: createMockPanelSnapshot(), source: "mock", error: MOCK_PANEL_DETAIL };
  },
  async subscribePanelState() {
    return () => {};
  },
  async getSessionStatus() {
    return { data: createMockSessionStatus(), source: "mock" };
  },
  async submitTask() {
    return { data: null, source: "mock", error: MOCK_SESSION_DETAIL };
  },
  async approveTask() {
    return { data: null, source: "mock", error: MOCK_SESSION_DETAIL };
  },
  async stopTask() {
    return { data: null, source: "mock", error: MOCK_SESSION_DETAIL };
  },
  async getTaskStatus() {
    return { data: null, source: "mock" };
  },
  async getTaskHistory() {
    return { data: createMockSessionHistory(), source: "mock" };
  },
  async listPendingApproval() {
    return { data: null, source: "mock" };
  },
  async subscribeSessionState() {
    return () => {};
  },
  async subscribeSessionStep() {
    return () => {};
  },
  async getHelperStatus() {
    return { data: createMockHelperLifecycleStatus(), source: "mock" };
  },
  async startHelper() {
    return {
      data: createMockHelperLifecycleStatus(),
      source: "mock",
      error: MOCK_HELPER_LIFECYCLE_DETAIL,
    };
  },
  async stopHelper() {
    return {
      data: createMockHelperLifecycleStatus(),
      source: "mock",
      error: MOCK_HELPER_LIFECYCLE_DETAIL,
    };
  },
  async getProviderConfig() {
    return { data: createMockProviderConfigView(), source: "mock" };
  },
  async saveProviderConfig() {
    return {
      data: createMockProviderConfigView(),
      source: "mock",
      error: MOCK_PROVIDER_CONFIG_DETAIL,
    };
  },
  async getConsentStatus() {
    const data: ConsentStatusView = {
      path: "",
      recorded: false,
      valid: false,
      state: "mock",
      disclosureVersion: 1,
      recipients: [],
      agreedAtMs: null,
      error: MOCK_CONSENT_DETAIL,
    };
    return { data, source: "mock" };
  },
  async recordConsent() {
    return {
      data: consentStatusUnavailable(MOCK_CONSENT_DETAIL, "mock", "consent_record"),
      source: "mock",
      error: MOCK_CONSENT_DETAIL,
      errorCode: "mock",
    };
  },
  async revokeConsent() {
    return {
      data: consentStatusUnavailable(MOCK_CONSENT_DETAIL, "mock", "consent_revoke"),
      source: "mock",
      error: MOCK_CONSENT_DETAIL,
      errorCode: "mock",
    };
  },
  async getMemorySettings() {
    return {
      data: memorySettingsUnavailable(MOCK_MEMORY_SETTINGS_DETAIL, "mock", "memory_settings_get"),
      source: "mock",
      error: MOCK_MEMORY_SETTINGS_DETAIL,
      errorCode: "mock",
    };
  },
  async gcMemory() {
    return {
      data: memoryActionUnavailable(MOCK_MEMORY_SETTINGS_DETAIL, "mock", "memory_settings_gc"),
      source: "mock",
      error: MOCK_MEMORY_SETTINGS_DETAIL,
      errorCode: "mock",
    };
  },
  async clearMemory() {
    return {
      data: memoryActionUnavailable(MOCK_MEMORY_SETTINGS_DETAIL, "mock", "memory_settings_clear"),
      source: "mock",
      error: MOCK_MEMORY_SETTINGS_DETAIL,
      errorCode: "mock",
    };
  },
  async getTraceSettings() {
    return {
      data: traceSettingsUnavailable(MOCK_TRACE_SETTINGS_DETAIL, "mock", "traces_settings_get"),
      source: "mock",
      error: MOCK_TRACE_SETTINGS_DETAIL,
      errorCode: "mock",
    };
  },
  async exportDiagnostics() {
    return {
      data: null,
      source: "mock",
      error: MOCK_DIAGNOSTICS_EXPORT_DETAIL,
      errorCode: "mock",
    };
  },
  async getConnectedAgents() {
    return {
      data: connectedAgentsUnavailable(MOCK_CONNECTED_AGENTS_DETAIL, "mock", "connected_agents_get"),
      source: "mock",
      error: MOCK_CONNECTED_AGENTS_DETAIL,
      errorCode: "mock",
    };
  },
  async getSkillsSettings() {
    return {
      data: skillsSettingsUnavailable(MOCK_SKILLS_SETTINGS_DETAIL, "mock", "skills_settings_get"),
      source: "mock",
      error: MOCK_SKILLS_SETTINGS_DETAIL,
      errorCode: "mock",
    };
  },
  async readSkill() {
    return {
      data: null,
      source: "mock",
      error: MOCK_SKILLS_SETTINGS_DETAIL,
      errorCode: "mock",
    };
  },
  async getBrowserSettings() {
    return {
      data: browserSettingsUnavailable(MOCK_BROWSER_SETTINGS_DETAIL, "mock", "browser_settings_get"),
      source: "mock",
      error: MOCK_BROWSER_SETTINGS_DETAIL,
      errorCode: "mock",
    };
  },
  async setBrowserEnabled() {
    return {
      data: browserSettingsUnavailable(MOCK_BROWSER_SETTINGS_DETAIL, "mock", "browser_settings_set"),
      source: "mock",
      error: MOCK_BROWSER_SETTINGS_DETAIL,
      errorCode: "mock",
    };
  },
  async ackBrowserFirstUse() {
    return {
      data: browserSettingsUnavailable(MOCK_BROWSER_SETTINGS_DETAIL, "mock", "browser_settings_ack"),
      source: "mock",
      error: MOCK_BROWSER_SETTINGS_DETAIL,
      errorCode: "mock",
    };
  },
  async setBrowserMcpGrant() {
    return {
      data: browserSettingsUnavailable(MOCK_BROWSER_SETTINGS_DETAIL, "mock", "browser_settings_mcp_grant"),
      source: "mock",
      error: MOCK_BROWSER_SETTINGS_DETAIL,
      errorCode: "mock",
    };
  },
  async voiceStatus() {
    return { data: createMockVoiceStatus(), source: "mock" };
  },
  async voiceStart() {
    return {
      data: voiceOutcomeUnavailable(MOCK_VOICE_DETAIL, "mock", "voice_start"),
      source: "mock",
      error: MOCK_VOICE_DETAIL,
      errorCode: "mock",
    };
  },
  async voicePoll() {
    return {
      data: voiceOutcomeUnavailable(MOCK_VOICE_DETAIL, "mock", "voice_poll"),
      source: "mock",
      error: MOCK_VOICE_DETAIL,
      errorCode: "mock",
    };
  },
  async voiceStop() {
    return {
      data: voiceOutcomeUnavailable(MOCK_VOICE_DETAIL, "mock", "voice_stop"),
      source: "mock",
      error: MOCK_VOICE_DETAIL,
      errorCode: "mock",
    };
  },
  async voiceCancel() {
    return {
      data: voiceOutcomeUnavailable(MOCK_VOICE_DETAIL, "mock", "voice_cancel"),
      source: "mock",
      error: MOCK_VOICE_DETAIL,
      errorCode: "mock",
    };
  },
  async voicePtt() {
    return {
      data: voiceOutcomeUnavailable(MOCK_VOICE_DETAIL, "mock", "voice_ptt"),
      source: "mock",
      error: MOCK_VOICE_DETAIL,
      errorCode: "mock",
    };
  },
  async voiceSpeak() {
    return {
      data: voiceOutcomeUnavailable(MOCK_VOICE_DETAIL, "mock", "voice_speak"),
      source: "mock",
      error: MOCK_VOICE_DETAIL,
      errorCode: "mock",
    };
  },
  async voiceTakeTurns() {
    return {
      data: [],
      source: "mock",
      error: MOCK_VOICE_DETAIL,
      errorCode: "mock",
    };
  },
  async voiceDispatchTurns(mode) {
    return {
      data: createEmptyVoiceDispatchView(mode ?? "dry-run"),
      source: "mock",
      error: MOCK_VOICE_DETAIL,
      errorCode: "mock",
    };
  },
  async subscribeVoiceEvent() {
    return () => {};
  },
};
