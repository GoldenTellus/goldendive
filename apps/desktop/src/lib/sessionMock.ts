// Explicit web-preview mock session data (never claims live success).

import type { HelperHealth } from "./bridgeTypes";
import type {
  SessionHistory,
  SessionPanelState,
  SessionRunStatus,
} from "./session";
import {
  MOCK_SESSION_DETAIL,
  SESSION_DEFAULT_MODE,
  SESSION_HISTORY_LIMIT,
  SESSION_MODES,
} from "./session";

function mockHelper(): HelperHealth {
  return {
    state: "notConnected",
    available: false,
    code: "mock",
    simulated: true,
    liveProbe: false,
    detail: `${MOCK_SESSION_DETAIL} Helper socket is not connected.`,
    socketPath: "",
  };
}

export function createMockSessionStatus(): SessionRunStatus {
  return {
    state: "unavailable",
    simulated: true,
    liveProbe: false,
    mode: SESSION_DEFAULT_MODE,
    defaultMode: SESSION_DEFAULT_MODE,
    modes: [...SESSION_MODES],
    helper: mockHelper(),
    socketPath: "",
    helperAvailable: false,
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
      detail: MOCK_SESSION_DETAIL,
    },
    approval: { pending: false, count: 0, approvalId: null, name: null },
    historyCount: 0,
    detail: MOCK_SESSION_DETAIL,
    limitations: [MOCK_SESSION_DETAIL],
  };
}

export function createMockSessionHistory(): SessionHistory {
  return { entries: [], limit: SESSION_HISTORY_LIMIT, count: 0, simulated: true };
}

export function createMockSessionPanelState(): SessionPanelState {
  return {
    source: "mock",
    loading: false,
    error: null,
    errorCode: null,
    errorStatus: null,
    status: createMockSessionStatus(),
    currentTask: null,
    history: [],
    historyLimit: SESSION_HISTORY_LIMIT,
    busy: "idle",
    liveSteps: [],
  };
}
