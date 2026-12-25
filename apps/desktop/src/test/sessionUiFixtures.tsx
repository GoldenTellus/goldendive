// Shared SSR fixtures for session UI tests (not imported by app entry points).

import { renderToStaticMarkup } from "react-dom/server";
import type { ReactNode } from "react";
import {
  SESSION_HISTORY_LIMIT,
  type PendingApproval,
  type SessionHistoryEntry,
  type SessionPanelState,
  type SessionRunStatus,
  type SessionTask,
} from "../lib/session";
import { SessionRunPanelView } from "../components/session/SessionRunPanelView";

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
      detail: "helper health ok at /tmp/native.sock",
      socketPath: "/tmp/native.sock",
      pid: 4242,
      helperVersion: "0.1.0",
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
    limitations: ["Dry-run is the default and never dispatches OS input."],
    ...overrides,
  };
}

export function pending(overrides: Partial<PendingApproval> = {}): PendingApproval {
  return {
    approvalId: "task-7-approval-1",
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
    taskId: "task-7",
    status: "done",
    mode: "dry-run",
    apps: ["Safari"],
    maxTurns: 20,
    maxSeconds: 300,
    approve: "acts",
    approvalSeconds: 300,
    steps: [
      { step: 1, tool: "click", app: "Safari", effect: "unverifiable", note: null },
      { step: 2, tool: "type_text", app: "Safari", effect: "unverifiable", note: null },
    ],
    stepsTotal: 2,
    receipts: [
      { stepId: "s1", ok: true, effect: "unverifiable", route: "dry-run", errorCode: null, hint: null, evidence: "{\"op\":\"pointer.click\"}" },
      { stepId: "s2", ok: true, effect: "unverifiable", route: "dry-run", errorCode: null, hint: null, evidence: "{\"op\":\"text.type\"}" },
    ],
    pending: null,
    result: { effect: "unverifiable", mode: "dry-run", stepsRun: 2, receipts: [] },
    error: null,
    summary: "dry-run · 2 step(s): click, type_text",
    startedAtMs: 1000,
    updatedAtMs: 2000,
    simulated: false,
    ...overrides,
  };
}

export function historyEntry(overrides: Partial<SessionHistoryEntry> = {}): SessionHistoryEntry {
  return {
    taskId: "task-7",
    status: "done",
    mode: "dry-run",
    apps: ["Safari"],
    summary: "dry-run · 2 step(s): click, type_text",
    stepCount: 2,
    stepsTotal: 2,
    effect: "unverifiable",
    errorCode: null,
    errorMessage: null,
    startedAtMs: 1000,
    updatedAtMs: 2000,
    simulated: false,
    ...overrides,
  };
}

export function panel(overrides: Partial<SessionPanelState> = {}): SessionPanelState {
  return {
    source: "tauri",
    loading: false,
    error: null,
    errorCode: null,
    errorStatus: null,
    status: liveStatus(),
    currentTask: null,
    history: [],
    historyLimit: SESSION_HISTORY_LIMIT,
    busy: "idle",
    liveSteps: [],
    ...overrides,
  };
}

export function render(node: ReactNode): string {
  return renderToStaticMarkup(node);
}

export function renderPanel(state: SessionPanelState): string {
  return render(
    <SessionRunPanelView
      state={state}
      onSubmit={() => {}}
      onApprove={() => {}}
      onStop={() => {}}
    />,
  );
}

