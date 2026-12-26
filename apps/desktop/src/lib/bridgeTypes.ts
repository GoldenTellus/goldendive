// Shared types and disclosure/owner-step constants for the desktop bridge.

import {
  KeyPolicy,
  PanelLevel,
  SharingMode,
  WindowKind,
} from "./panels";
import type { HelperLifecycleStatus } from "./helperLifecycle";
import type { PanelId, PanelMonitor, PanelSnapshot } from "./panelWindows";
import type { ProviderConfigInput, ProviderConfigView } from "./providerConfig";
import type { ConsentStatusView } from "./consent";
import type { MemoryActionView, MemorySettingsView } from "./memorySettings";
import type { TraceSettingsView } from "./traceSettings";
import type { ConnectedAgentsView } from "./connectedAgents";
import type { DiagnosticsExportView } from "./diagnosticsExport";
import type { SkillDetailView, SkillsSettingsView } from "./skillsSettings";
import type { BrowserSettingsView } from "./browserSettings";
import type {
  VoiceDispatchMode,
  VoiceDispatchView,
  VoiceEventView,
  VoiceOutcomeView,
  VoiceStartRequest,
  VoiceStatusView,
  VoiceTurnView,
} from "./voiceRuntime";
import type {
  PendingApproval,
  SessionHistory,
  SessionRunStatus,
  SessionStateEvent,
  SessionStepEvent,
  SessionTask,
  StopTaskResult,
  SubmitTaskInput,
} from "./session";

export type BridgeSource = "tauri" | "mock";

export interface BridgeData<T> {
  data: T;
  source: BridgeSource;
  error?: string;
  /** Structured session/command error code when Tauri rejects with SessionError. */
  errorCode?: string;
  /** Structured session/command HTTP-like status (e.g. 503 helper/planner unavailable). */
  errorStatus?: number;
}

export interface SessionStatus {
  state: "inactive" | "blocked" | "ready";
  simulated: boolean;
  detail: string;
}

export type HelperState = "notConnected" | "unavailable" | "degraded" | "ok";

/**
 * Read-only helper health probe result. `available` is true only when the
 * helper answered `ok:true`; `simulated`/`liveProbe` distinguish mock web
 * preview data from real (live or unavailable) socket probes.
 */
export interface HelperHealth {
  state: HelperState;
  available: boolean;
  code: string;
  simulated: boolean;
  liveProbe: boolean;
  detail: string;
  socketPath: string;
  pid?: number | null;
  helperVersion?: string | null;
  authRequired?: boolean | null;
  session?: string | null;
  accessibility?: boolean | null;
  screenRecording?: boolean | null;
}

export interface RelayForceLock {
  state: string;
  reason: string;
}

export interface RelaySafety {
  enabled: boolean;
  failClosed: boolean;
  requireConfirmation: boolean;
  highRisk: boolean;
  confirmationPending: boolean;
  confirmationRemainingMs: number;
  last: string | null;
}

export interface RelayBridge {
  kind: string;
  ready: boolean;
  connected: boolean;
  kbdReady: boolean;
  pointingReady: boolean;
  driverActivated: boolean;
  driverConnected: boolean;
  versionMismatch: boolean;
  bridgePid: number;
  reportsSent: number;
  reportsFailed: number;
  detail: string;
}

export interface RelayTaps {
  createdMask: number;
  complete: boolean;
  prereqsReady: boolean;
  rebuilds: number;
  disabledCount: number;
}

export interface RelayCounters {
  events: number;
  relayed: number;
  passed: number;
  consumed: number;
  relayReports: number;
  relayKbd: number;
  relayPointing: number;
  relayScroll: number;
  resets: number;
  resetsOverflow: number;
  resetsTakeover: number;
  resetsOffline: number;
  resetsRecovery: number;
  resetsExit: number;
  watchdogMouseReleases: number;
  watchdogKbdReleases: number;
  f42Stamps: number;
  f42Strips: number;
  forceLocks: number;
  forceLockDenials: number;
  safetyDenials: number;
  senderRejections: number;
  shapeRejections: number;
  imeBypass: number;
  sysdefPassthrough: number;
  tapRetired: number;
  warpFallbacks: number;
  cursorSteps: number;
  movesCoalesced: number;
  evictedMoves: number;
  droppedMoves: number;
  scrollDeferred: number;
  bridgeFailures: number;
  helperNoop: number;
}

export type RelayStateValue = "unconfigured" | "running" | "configured" | "unavailable" | "error";

/**
 * Read-only relay worker status from the control socket. `available` is true
 * only when the worker answered a valid `ok:true` status; `unavailable` means
 * the control socket was missing/refused/timed out (worker not running).
 */
export interface RelayState {
  state: RelayStateValue;
  available: boolean;
  code: string;
  simulated: boolean;
  liveProbe: boolean;
  detail: string;
  socketPath: string;
  mode?: string | null;
  schemaVersion?: string | null;
  safety?: RelaySafety | null;
  bridge?: RelayBridge | null;
  taps?: RelayTaps | null;
  counters?: RelayCounters | null;
  forceLock?: RelayForceLock | null;
}

export interface BackendStatus {
  appName: string;
  version: string;
  buildProfile: string;
  platform: string;
  arch: string;
  simulated: boolean;
  liveProbe: boolean;
  backendWiring: string;
  session: SessionStatus;
  helper: HelperHealth;
  relay: RelayState;
  commands: string[];
}

export interface AppVersionInfo {
  name: string;
  version: string;
  tauriVersion: string;
  buildProfile: string;
}

export type PermissionId = "accessibility" | "screenRecording" | "microphone" | "inputMonitoring";
export type PermissionStateValue =
  | "granted"
  | "notGranted"
  | "denied"
  | "notDetermined"
  | "restricted"
  | "unknown"
  | "unsupported"
  | "error";

export interface PermissionItem {
  id: PermissionId;
  label: string;
  state: PermissionStateValue;
  probed: boolean;
  method: string;
  detail: string;
  ownerStep: string;
}

export interface DriverExtensionStatus {
  state: "installed" | "partial" | "notDetected" | "unknown" | "unsupported";
  detectedPaths: string[];
  probed: boolean;
  detail: string;
  approvalNote: string;
}

export interface PermissionStatus {
  platform: string;
  probed: boolean;
  checkedAtMs: number | null;
  simulated: boolean;
  items: PermissionItem[];
  driverExtension: DriverExtensionStatus;
  note: string;
}

export interface PanelSpecDto {
  kind: WindowKind;
  level: PanelLevel;
  nonactivating: boolean;
  clickThrough: boolean;
  keyPolicy: KeyPolicy;
  sharing: SharingMode;
  source: string;
  liveProbe: boolean;
  note: string;
}

export function helperPillTone(state: HelperState): "ok" | "warn" {
  return state === "ok" ? "ok" : "warn";
}

export function relayPillTone(state: RelayStateValue): "ok" | "warn" | "bad" {
  if (state === "running" || state === "configured") return "ok";
  if (state === "error") return "bad";
  return "warn";
}

export const REQUIRED_PERMISSION_ORDER: readonly PermissionId[] = [
  "accessibility",
  "screenRecording",
  "microphone",
  "inputMonitoring",
];

export const OWNER_STEPS: Record<PermissionId | "driverExtension", string> = {
  accessibility:
    "System Settings → Privacy & Security → Accessibility → enable goldendive. Preflight: AXIsProcessTrusted() (read-only).",
  screenRecording:
    "System Settings → Privacy & Security → Screen & System Audio Recording → enable goldendive; quit and reopen after granting. Preflight: CGPreflightScreenCaptureAccess() (read-only).",
  microphone:
    "System Settings → Privacy & Security → Microphone → enable goldendive. Preflight: AVCaptureDevice.authorizationStatus(audio) (read-only; no prompt).",
  inputMonitoring:
    "System Settings → Privacy & Security → Input Monitoring → enable goldendive. Preflight: CGPreflightListenEventAccess() (read-only).",
  driverExtension:
    "Optional: install Karabiner-DriverKit-VirtualHIDDevice v9 + bridge with scripts/install_vhid.sh, then approve the extension in System Settings → General → Login Items & Extensions → Driver Extensions. The shell never installs/removes drivers or runs tccutil.",
};

export const TAURI_COMMANDS = [
  "backend_status",
  "app_version",
  "helper_health",
  "relay_state",
  "permission_status",
  "panel_specs",
  "panel_state",
  "panel_monitors",
  "open_panel",
  "close_panel",
  "hide_panels",
  "set_panel_click_through",
  "panel_native_probe",
  "session_status",
  "submit_task",
  "approve_task",
  "stop_task",
  "task_status",
  "task_history",
  "list_pending_approval",
  "helper_start",
  "helper_stop",
  "helper_status",
  "provider_config_get",
  "provider_config_save",
  "consent_status",
  "consent_record",
  "consent_revoke",
  "memory_settings_get",
  "memory_settings_gc",
  "memory_settings_clear",
  "traces_settings_get",
  "connected_agents_get",
  "diagnostics_export",
  "skills_settings_get",
  "skills_settings_read",
  "browser_settings_get",
  "browser_settings_set",
  "browser_settings_ack",
  "browser_settings_mcp_grant",
  "voice_status",
  "voice_start",
  "voice_poll",
  "voice_stop",
  "voice_cancel",
  "voice_ptt",
  "voice_speak",
  "voice_take_turns",
  "voice_dispatch_turns",
] as const;

export const MOCK_DETAIL =
  "Web preview mock: the Tauri backend, helper socket and in-process session service are unavailable in the browser preview. No live state is reported.";

export type TauriInvoke = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;

export interface TauriEvent<T> {
  payload: T;
}

export type TauriListen = <T>(
  event: string,
  handler: (event: TauriEvent<T>) => void,
) => Promise<() => void>;

export interface DesktopBridge {
  readonly kind: BridgeSource;
  getStatus(): Promise<BridgeData<BackendStatus>>;
  getVersion(): Promise<BridgeData<AppVersionInfo>>;
  getHelperHealth(): Promise<BridgeData<HelperHealth>>;
  getRelayState(): Promise<BridgeData<RelayState>>;
  getPermissionStatus(): Promise<BridgeData<PermissionStatus>>;
  getPanelSpecs(): Promise<BridgeData<PanelSpecDto[]>>;
  getPanelState(): Promise<BridgeData<PanelSnapshot>>;
  getPanelMonitors(): Promise<BridgeData<PanelMonitor[]>>;
  openPanel(kind: PanelId, monitor?: number): Promise<BridgeData<PanelSnapshot>>;
  closePanel(kind: PanelId): Promise<BridgeData<PanelSnapshot>>;
  hidePanels(): Promise<BridgeData<PanelSnapshot>>;
  setPanelClickThrough(kind: PanelId, clickThrough: boolean): Promise<BridgeData<PanelSnapshot>>;
  subscribePanelState(handler: (snapshot: PanelSnapshot) => void): Promise<() => void>;
  getSessionStatus(): Promise<BridgeData<SessionRunStatus>>;
  submitTask(input: SubmitTaskInput): Promise<BridgeData<SessionTask | null>>;
  approveTask(approvalId: string, approved: boolean): Promise<BridgeData<SessionTask | null>>;
  stopTask(taskId?: string): Promise<BridgeData<StopTaskResult | null>>;
  getTaskStatus(taskId?: string): Promise<BridgeData<SessionTask | null>>;
  getTaskHistory(): Promise<BridgeData<SessionHistory>>;
  listPendingApproval(): Promise<BridgeData<PendingApproval | null>>;
  subscribeSessionState(handler: (event: SessionStateEvent) => void): Promise<() => void>;
  subscribeSessionStep(handler: (event: SessionStepEvent) => void): Promise<() => void>;
  getHelperStatus(): Promise<BridgeData<HelperLifecycleStatus>>;
  startHelper(socketPath?: string): Promise<BridgeData<HelperLifecycleStatus>>;
  stopHelper(): Promise<BridgeData<HelperLifecycleStatus>>;
  getProviderConfig(): Promise<BridgeData<ProviderConfigView>>;
  saveProviderConfig(input: ProviderConfigInput): Promise<BridgeData<ProviderConfigView>>;
  getConsentStatus(): Promise<BridgeData<ConsentStatusView>>;
  recordConsent(recipients: string[], disclosureVersion: number): Promise<BridgeData<ConsentStatusView>>;
  revokeConsent(): Promise<BridgeData<ConsentStatusView>>;
  getMemorySettings(): Promise<BridgeData<MemorySettingsView>>;
  gcMemory(): Promise<BridgeData<MemoryActionView>>;
  clearMemory(confirm: boolean): Promise<BridgeData<MemoryActionView>>;
  getTraceSettings(limit?: number): Promise<BridgeData<TraceSettingsView>>;
  getConnectedAgents(): Promise<BridgeData<ConnectedAgentsView>>;
  exportDiagnostics(summary: string): Promise<BridgeData<DiagnosticsExportView | null>>;
  getSkillsSettings(): Promise<BridgeData<SkillsSettingsView>>;
  readSkill(id: string): Promise<BridgeData<SkillDetailView | null>>;
  getBrowserSettings(): Promise<BridgeData<BrowserSettingsView>>;
  setBrowserEnabled(browser: string, enabled: boolean): Promise<BridgeData<BrowserSettingsView>>;
  ackBrowserFirstUse(): Promise<BridgeData<BrowserSettingsView>>;
  setBrowserMcpGrant(granted: boolean): Promise<BridgeData<BrowserSettingsView>>;
  voiceStatus(): Promise<BridgeData<VoiceStatusView>>;
  voiceStart(input?: VoiceStartRequest): Promise<BridgeData<VoiceOutcomeView>>;
  voicePoll(): Promise<BridgeData<VoiceOutcomeView>>;
  voiceStop(): Promise<BridgeData<VoiceOutcomeView>>;
  voiceCancel(): Promise<BridgeData<VoiceOutcomeView>>;
  voicePtt(pressed: boolean): Promise<BridgeData<VoiceOutcomeView>>;
  voiceSpeak(text: string): Promise<BridgeData<VoiceOutcomeView>>;
  voiceTakeTurns(): Promise<BridgeData<VoiceTurnView[]>>;
  voiceDispatchTurns(
    mode?: VoiceDispatchMode,
    apps?: string[],
    turnIds?: number[],
  ): Promise<BridgeData<VoiceDispatchView>>;
  subscribeVoiceEvent(handler: (event: VoiceEventView) => void): Promise<() => void>;
}
