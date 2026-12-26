// Helper process lifecycle types and pure view helpers. The raw auth token is
// never part of the frontend payload, bridge, or UI: only booleans/status.

import type { HelperHealth } from "./bridgeTypes";

export type HelperLifecycleState =
  | "running"
  | "external"
  | "auth_required"
  | "degraded"
  | "unavailable"
  | "stopped"
  | "error"
  | "mock";

export interface HelperPreflight {
  binaryPath: string;
  binaryExists: boolean;
  binaryExecutable: boolean;
  tccProbed: boolean;
  tccNote: string;
  accessibility: boolean | null;
  screenRecording: boolean | null;
  inputMonitoring: boolean | null;
  issues: string[];
}

export interface HelperLifecycleStatus {
  state: HelperLifecycleState | string;
  ok: boolean;
  code: string;
  detail: string;
  simulated: boolean;
  liveProbe: boolean;
  ownedByApp: boolean;
  running: boolean;
  socketPath: string;
  pid?: number | null;
  startedAtMs?: number | null;
  tokenInMemory: boolean;
  authRequired?: boolean | null;
  helperVersion?: string | null;
  health: HelperHealth;
  preflight: HelperPreflight;
  outputTail?: string | null;
  lastError?: string | null;
}

export const HELPER_TCC_NOTE =
  "The helper is spawned from the app bundle's bundled goldendive-helper sidecar when present (otherwise this app's own executable). Ad-hoc/unsigned rebuilds give each executable its own cdhash identity, so macOS may require separate or re-granted Accessibility, Screen Recording, Input Monitoring and Microphone permissions for the app and/or helper; verify in System Settings. This shell never runs tccutil, prompts for permissions, or modifies TCC.";

export const MOCK_HELPER_LIFECYCLE_DETAIL =
  "Web preview mock: the helper lifecycle (helper_start/helper_stop/helper_status) requires the Tauri desktop runtime. No process is spawned or stopped in the browser preview.";

export function helperLifecycleTone(state: string): "ok" | "warn" | "bad" | "info" | "neutral" {
  if (state === "running" || state === "external") return "ok";
  if (state === "auth_required" || state === "stopped" || state === "degraded") return "warn";
  if (state === "error") return "bad";
  if (state === "mock") return "neutral";
  return "neutral";
}

export function helperLifecycleLabel(state: string): string {
  switch (state) {
    case "running":
      return "running (started by app)";
    case "external":
      return "external helper running";
    case "auth_required":
      return "auth required";
    case "degraded":
      return "degraded";
    case "unavailable":
      return "not running / unavailable";
    case "stopped":
      return "stopped";
    case "error":
      return "error";
    case "mock":
      return "mock preview";
    default:
      return state;
  }
}

export function helperCanStart(status: HelperLifecycleStatus): boolean {
  if (status.simulated) return false;
  if (status.ownedByApp && status.running) return false;
  return status.state !== "running";
}

export function helperCanStop(status: HelperLifecycleStatus): boolean {
  if (status.simulated) return false;
  return status.ownedByApp;
}

function emptyPreflight(issue: string): HelperPreflight {
  return {
    binaryPath: "",
    binaryExists: false,
    binaryExecutable: false,
    tccProbed: false,
    tccNote: HELPER_TCC_NOTE,
    accessibility: null,
    screenRecording: null,
    inputMonitoring: null,
    issues: [issue],
  };
}

export function helperLifecycleUnavailable(
  message: string,
  code = "ipc_error",
  command = "helper_status",
): HelperLifecycleStatus {
  const detail = `Tauri ${command} command failed: ${message}. No live helper state is reported.`;
  return {
    state: "error",
    ok: false,
    code,
    detail,
    simulated: false,
    liveProbe: false,
    ownedByApp: false,
    running: false,
    socketPath: "",
    pid: null,
    startedAtMs: null,
    tokenInMemory: false,
    authRequired: null,
    helperVersion: null,
    health: {
      state: "unavailable",
      available: false,
      code,
      simulated: false,
      liveProbe: false,
      detail,
      socketPath: "",
    },
    preflight: emptyPreflight(detail),
    outputTail: null,
    lastError: detail,
  };
}

export function createMockHelperLifecycle(health: HelperHealth): HelperLifecycleStatus {
  const detail = `${MOCK_HELPER_LIFECYCLE_DETAIL} Helper is not connected.`;
  return {
    state: "mock",
    ok: false,
    code: "mock",
    detail,
    simulated: true,
    liveProbe: false,
    ownedByApp: false,
    running: false,
    socketPath: "",
    pid: null,
    startedAtMs: null,
    tokenInMemory: false,
    authRequired: null,
    helperVersion: null,
    health,
    preflight: emptyPreflight("Web preview mock: no helper binary or TCC preflight is resolved."),
    outputTail: null,
    lastError: null,
  };
}

export function formatTccFlag(value: boolean | null | undefined): string {
  if (value === true) return "granted";
  if (value === false) return "not granted";
  return "unknown";
}
