// Session/run contract types and pure UI helpers.
// Mirrors apps/desktop/src-tauri/src/session/types.rs (camelCase). The Tauri
// session service is the authority; the web preview mock never claims success.

import type { HelperHealth } from "./bridgeTypes";

export const SESSION_STATE_EVENT = "session://state";
export const SESSION_STEP_EVENT = "session://step";
export const SESSION_DEFAULT_MODE = "dry-run";
export const SESSION_MODES = ["dry-run", "background", "drive"] as const;
export type SessionMode = (typeof SESSION_MODES)[number];
export type SessionTaskStatus = "idle" | "running" | "done" | "error" | "stopped" | "timeout";
export type SessionStatusState =
  | "ready"
  | "running"
  | "waiting_approval"
  | "helper_unavailable"
  | "unsupported"
  | "unavailable";

export const SESSION_MODE_LABELS: Record<SessionMode, string> = {
  "dry-run": "Dry-run (default, no OS input)",
  background: "Background (explicit helper dispatch)",
  drive: "Drive (explicit consent + confirmation)",
};

export const SESSION_MODE_HINTS: Record<SessionMode, string> = {
  "dry-run": "Plans and returns dry-run receipts; never sends input to the helper.",
  background: "Dispatches through the helper socket only after you select this mode; SafetyGate confirmations suspend for Allow/Deny.",
  drive: "Requires explicit consent below and still suspends for an Allow confirmation before any step runs.",
};

export const SESSION_LINE_EXAMPLES = [
  'click 120 240',
  'type "hello from goldendive"',
  "press cmd+l",
  "scroll 400 300 0 -200",
  "inspect 0 0 400 300",
  "wait 200",
] as const;

export const SESSION_HISTORY_LIMIT = 32;
export const SESSION_INSTRUCTION_MAX_CHARS = 8192;
export const SESSION_MAX_TURNS_MIN = 1;
export const SESSION_MAX_TURNS_MAX = 40;
export const SESSION_MAX_SECONDS_MIN = 10;
export const SESSION_MAX_SECONDS_MAX = 900;
export const MOCK_SESSION_DETAIL =
  "Web preview mock: the in-process Tauri session service and helper socket are unavailable. No task is submitted, approved or simulated as success.";

export interface SessionTaskStep {
  step: number;
  tool: string;
  app?: string | null;
  effect?: string | null;
  note?: string | null;
}

export interface SessionReceipt {
  stepId?: string | null;
  ok: boolean;
  effect: string;
  route?: string | null;
  errorCode?: string | null;
  hint?: string | null;
  evidence?: string | null;
}

export interface SessionTaskError {
  code: string;
  message: string;
}

export interface PendingApproval {
  approvalId: string;
  name: string;
  args: unknown;
  app: string;
  target: unknown;
  secureField: boolean;
  reason: string;
  driveConsent: boolean;
  approvalSeconds: number;
  expiresAtMs: number;
  remainingMs: number;
  expired: boolean;
}

export interface SessionTask {
  taskId: string;
  status: SessionTaskStatus;
  mode: SessionMode;
  apps: string[];
  maxTurns: number;
  maxSeconds: number;
  approve: "acts" | "none";
  approvalSeconds: number;
  steps: SessionTaskStep[];
  stepsTotal: number;
  receipts: SessionReceipt[];
  pending: PendingApproval | null;
  result: unknown;
  error: SessionTaskError | null;
  summary: string;
  startedAtMs: number;
  updatedAtMs: number;
  simulated: boolean;
}

export interface SessionQueueSummary {
  maxConcurrent: number;
  active: number;
  waitingApproval: number;
  historyCount: number;
  historyLimit: number;
  persisted: boolean;
  detail: string;
}

export interface SessionApprovalSummary {
  pending: boolean;
  count: number;
  approvalId: string | null;
  name: string | null;
}

export interface SessionRunStatus {
  state: SessionStatusState;
  simulated: boolean;
  liveProbe: boolean;
  mode: SessionMode;
  defaultMode: SessionMode;
  modes: SessionMode[];
  helper: HelperHealth;
  socketPath: string;
  helperAvailable: boolean;
  activeTaskId: string | null;
  activeStatus: SessionTaskStatus | null;
  pendingApproval: PendingApproval | null;
  queue: SessionQueueSummary;
  approval: SessionApprovalSummary;
  historyCount: number;
  detail: string;
  limitations: string[];
}

export interface SessionHistoryEntry {
  taskId: string;
  status: SessionTaskStatus;
  mode: SessionMode;
  apps: string[];
  summary: string;
  stepCount: number;
  stepsTotal: number;
  effect: string | null;
  errorCode: string | null;
  errorMessage: string | null;
  startedAtMs: number;
  updatedAtMs: number;
  simulated: boolean;
}

export interface SessionHistory {
  entries: SessionHistoryEntry[];
  limit: number;
  count: number;
  simulated: boolean;
}

export interface StopTaskResult {
  stopped: boolean;
  task: SessionTask | null;
}

export interface SessionStateEvent {
  status: SessionRunStatus;
  currentTask: SessionTask | null;
  history: SessionHistoryEntry[];
}

/** Mirrors apps/desktop/src-tauri/src/session/stream.rs `SessionStepEvent`. */
export interface SessionStepEvent {
  taskId: string;
  event: string;
  planId?: string | null;
  cursor?: string | null;
  stepId?: string | null;
  op?: string | null;
  index?: number | null;
  mode?: string | null;
  stepCount?: number | null;
  effect?: string | null;
  ok?: boolean | null;
  route?: string | null;
  errorCode?: string | null;
  attempt?: number | null;
  backoffMs?: number | null;
  timeoutMs?: number | null;
  outcome?: string | null;
  timedOut?: boolean | null;
  aborted?: boolean | null;
  stepsRun?: number | null;
  app?: string | null;
  reason?: string | null;
}

export interface SubmitTaskInput {
  instruction: string;
  apps?: string[];
  mode?: SessionMode;
  maxTurns?: number;
  maxSeconds?: number;
  approve?: "acts" | "none";
  approvalSeconds?: number;
  driveConsent?: boolean;
}

export type SessionBusy = "idle" | "submitting" | "approving" | "stopping";

export interface SessionPanelState {
  source: "tauri" | "mock";
  loading: boolean;
  error: string | null;
  errorCode?: string | null;
  errorStatus?: number | null;
  status: SessionRunStatus;
  currentTask: SessionTask | null;
  history: SessionHistoryEntry[];
  historyLimit: number;
  busy: SessionBusy;
  liveSteps: SessionStepEvent[];
}

export function isSessionMode(value: string): value is SessionMode {
  return (SESSION_MODES as readonly string[]).includes(value);
}

/** Frontend UX validation; the Rust ControlPlane parse_task_request is authoritative. */
export function validateSubmitInput(input: SubmitTaskInput): string | null {
  const instruction = input.instruction.trim();
  if (!instruction) return "Instruction is required (use safe line commands such as: click 120 240).";
  if (instruction.length > SESSION_INSTRUCTION_MAX_CHARS) {
    return `Instruction must be at most ${SESSION_INSTRUCTION_MAX_CHARS} characters.`;
  }
  if (input.mode !== undefined && !isSessionMode(input.mode)) return `Unsupported mode: ${input.mode}.`;
  if (input.maxTurns !== undefined && (input.maxTurns < SESSION_MAX_TURNS_MIN || input.maxTurns > SESSION_MAX_TURNS_MAX)) {
    return `maxTurns must be between ${SESSION_MAX_TURNS_MIN} and ${SESSION_MAX_TURNS_MAX}.`;
  }
  if (
    input.maxSeconds !== undefined &&
    (input.maxSeconds < SESSION_MAX_SECONDS_MIN || input.maxSeconds > SESSION_MAX_SECONDS_MAX)
  ) {
    return `maxSeconds must be between ${SESSION_MAX_SECONDS_MIN} and ${SESSION_MAX_SECONDS_MAX}.`;
  }
  if ((input.mode ?? SESSION_DEFAULT_MODE) === "drive" && input.driveConsent !== true) {
    return "Drive mode requires explicit consent before submitting, and still suspends for Allow confirmation.";
  }
  return null;
}

export function sessionStateTone(
  state: SessionStatusState,
): "ok" | "warn" | "bad" | "info" | "neutral" {
  if (state === "ready") return "ok";
  if (state === "running" || state === "waiting_approval") return "warn";
  if (state === "helper_unavailable" || state === "unsupported" || state === "unavailable") return "bad";
  return "neutral";
}

export function taskStateTone(status: SessionTaskStatus): "ok" | "warn" | "bad" | "info" | "neutral" {
  if (status === "done") return "ok";
  if (status === "running") return "info";
  if (status === "error" || status === "timeout") return "bad";
  if (status === "stopped") return "warn";
  return "neutral";
}

export function pendingRemainingSeconds(pending: PendingApproval): number {
  if (pending.expired || pending.remainingMs <= 0) return 0;
  return Math.ceil(pending.remainingMs / 1000);
}

export function describePendingApproval(pending: PendingApproval): string {
  const kind = pending.driveConsent ? "drive consent" : "SafetyGate confirmation";
  const app = pending.app ? ` in ${pending.app}` : "";
  return `${kind} · ${pending.name}${app} · ${pending.reason || "confirmation required"}`;
}

export function taskEffect(task: SessionTask | null): string | null {
  if (!task || typeof task.result !== "object" || task.result === null) return null;
  const value = (task.result as { effect?: unknown }).effect;
  return typeof value === "string" ? value : null;
}

export function historyEntryTone(entry: SessionHistoryEntry): "ok" | "warn" | "bad" | "info" {
  return taskStateTone(entry.status) === "neutral" ? "info" : (taskStateTone(entry.status) as "ok" | "warn" | "bad" | "info");
}
