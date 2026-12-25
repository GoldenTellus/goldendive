// Shared types and disclosure/owner-step constants for the desktop bridge.

import {
  KeyPolicy,
  PanelLevel,
  SharingMode,
  WindowKind,
} from "./panels";

export type BridgeSource = "tauri" | "mock";

export interface BridgeData<T> {
  data: T;
  source: BridgeSource;
  error?: string;
}

export interface SessionStatus {
  state: "inactive" | "blocked" | "ready";
  simulated: boolean;
  detail: string;
}

export interface HelperHealth {
  state: "notConnected" | "ok" | "degraded";
  simulated: boolean;
  detail: string;
}

export interface RelayState {
  state: "unconfigured" | "configured" | "error";
  simulated: boolean;
  detail: string;
}

export interface BackendStatus {
  appName: string;
  version: string;
  buildProfile: string;
  platform: string;
  arch: string;
  simulated: boolean;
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
] as const;

export const MOCK_DETAIL =
  "Stub in-memory backend: gd-mcp/helper wiring is not implemented in this shell. No live state is reported.";

export type TauriInvoke = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;

export interface DesktopBridge {
  readonly kind: BridgeSource;
  getStatus(): Promise<BridgeData<BackendStatus>>;
  getVersion(): Promise<BridgeData<AppVersionInfo>>;
  getHelperHealth(): Promise<BridgeData<HelperHealth>>;
  getRelayState(): Promise<BridgeData<RelayState>>;
  getPermissionStatus(): Promise<BridgeData<PermissionStatus>>;
  getPanelSpecs(): Promise<BridgeData<PanelSpecDto[]>>;
}
