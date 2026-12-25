// Shared session test fixtures (never bundled by app entry points).

import {
  SESSION_HISTORY_LIMIT,
  type PendingApproval,
  type SessionRunStatus,
  type SessionTask,
} from "../lib/session";

export function liveStatus(overrides: Partial<SessionRunStatus> = {}): SessionRunStatus {
  return {
    state: "ready",
    simulated: false,
    liveProbe: true,
    mode: "dry-run",
    defaultMode: "dry-run",
    modes: ["dry-run", "background", "drive"],
    helper: {
      state: "ok",
      available: true,
      code: "ok",
      simulated: false,
      liveProbe: true,
      detail: "helper health ok",
      socketPath: "/tmp/native.sock",
    },
    socketPath: "/tmp/native.sock",
    helperAvailable: true,
    activeTaskId: null,
    activeStatus: null,
    pendingApproval: null,
    queue: {
      maxConcurrent: 1,
      active: 0,
      waitingApproval: 0,
      historyCount: 0,
      historyLimit: SESSION_HISTORY_LIMIT,
      persisted: false,
      detail: "single active /agent/task slot",
    },
    approval: { pending: false, count: 0, approvalId: null, name: null },
    historyCount: 0,
    detail: "Helper socket available; session ready",
    limitations: ["dry-run default"],
    ...overrides,
  };
}

export function pendingApproval(overrides: Partial<PendingApproval> = {}): PendingApproval {
  return {
    approvalId: "task-1-approval-1",
    name: "type_text",
    args: { mode: "background", reason: "dangerous control name", tools: ["type_text"] },
    app: "Safari",
    target: { kind: "task_plan", mode: "background" },
    secureField: false,
    reason: "dangerous control name",
    driveConsent: false,
    approvalSeconds: 300,
    expiresAtMs: 1_700_000_300_000,
    remainingMs: 42_000,
    expired: false,
    ...overrides,
  };
}

export function task(overrides: Partial<SessionTask> = {}): SessionTask {
  return {
    taskId: "task-1",
    status: "done",
    mode: "dry-run",
    apps: ["Safari"],
    maxTurns: 20,
    maxSeconds: 300,
    approve: "acts",
    approvalSeconds: 300,
    steps: [{ step: 1, tool: "click", app: "Safari", effect: "unverifiable", note: null }],
    stepsTotal: 1,
    receipts: [
      {
        stepId: "s1",
        ok: true,
        effect: "unverifiable",
        route: "dry-run",
        errorCode: null,
        hint: null,
        evidence: "{\"op\":\"pointer.click\",\"step_id\":\"s1\"}",
      },
    ],
    pending: null,
    result: { effect: "unverifiable", mode: "dry-run", stepsRun: 1, receipts: [] },
    error: null,
    summary: "dry-run · 1 step(s): click",
    startedAtMs: 1000,
    updatedAtMs: 2000,
    simulated: false,
    ...overrides,
  };
}
