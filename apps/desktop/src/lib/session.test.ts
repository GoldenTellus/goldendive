import { describe, expect, it } from "vitest";
import {
  MOCK_SESSION_DETAIL,
  SESSION_HISTORY_LIMIT,
  SESSION_STATE_EVENT,
  describePendingApproval,
  isSessionMode,
  pendingRemainingSeconds,
  sessionStateTone,
  taskEffect,
  taskStateTone,
  validateSubmitInput,
} from "./session";
import { createMockSessionHistory, createMockSessionPanelState, createMockSessionStatus } from "./sessionMock";
import { TAURI_COMMANDS, mockBridge } from "./bridge";
import { pendingApproval, task } from "../test/sessionFixtures";

describe("session pure helpers", () => {
  it("validates instruction, ranges and drive consent", () => {
    expect(validateSubmitInput({ instruction: "click 10 20", mode: "dry-run" })).toBeNull();
    expect(validateSubmitInput({ instruction: "   " })).toContain("Instruction is required");
    expect(validateSubmitInput({ instruction: "x".repeat(8193) })).toContain("at most 8192");
    expect(validateSubmitInput({ instruction: "click 1 2", mode: "bogus" as never })).toContain("Unsupported mode");
    expect(validateSubmitInput({ instruction: "click 1 2", maxTurns: 0 })).toContain("maxTurns");
    expect(validateSubmitInput({ instruction: "click 1 2", maxTurns: 41 })).toContain("maxTurns");
    expect(validateSubmitInput({ instruction: "click 1 2", maxSeconds: 9 })).toContain("maxSeconds");
    expect(validateSubmitInput({ instruction: "click 1 2", maxSeconds: 901 })).toContain("maxSeconds");
    expect(validateSubmitInput({ instruction: "click 1 2", mode: "drive" })).toContain("explicit consent");
    expect(
      validateSubmitInput({ instruction: "click 1 2", mode: "drive", driveConsent: true }),
    ).toBeNull();
    expect(isSessionMode("background")).toBe(true);
    expect(isSessionMode("guide")).toBe(false);
  });

  it("describes pending approval, tones and task effect safely", () => {
    const pending = pendingApproval();
    expect(describePendingApproval(pending)).toContain("SafetyGate confirmation");
    expect(describePendingApproval(pending)).toContain("type_text");
    expect(describePendingApproval(pending)).toContain("Safari");
    expect(pendingRemainingSeconds(pending)).toBe(42);
    expect(pendingRemainingSeconds({ ...pending, expired: true })).toBe(0);
    expect(sessionStateTone("ready")).toBe("ok");
    expect(sessionStateTone("waiting_approval")).toBe("warn");
    expect(sessionStateTone("helper_unavailable")).toBe("bad");
    expect(taskStateTone("done")).toBe("ok");
    expect(taskStateTone("error")).toBe("bad");
    expect(taskEffect(task())).toBe("unverifiable");
    expect(taskEffect(null)).toBeNull();
  });

  it("mock session data never claims live success", async () => {
    const status = createMockSessionStatus();
    expect(status.simulated).toBe(true);
    expect(status.liveProbe).toBe(false);
    expect(status.state).toBe("unavailable");
    expect(status.helperAvailable).toBe(false);
    expect(status.detail).toBe(MOCK_SESSION_DETAIL);
    expect(status.queue.persisted).toBe(false);
    const state = createMockSessionPanelState();
    expect(state.source).toBe("mock");
    expect(state.history).toEqual([]);
    expect(createMockSessionHistory().simulated).toBe(true);
    expect(TAURI_COMMANDS).toContain("session_status");
    expect(TAURI_COMMANDS).toContain("list_pending_approval");

    const submit = await mockBridge.submitTask({ instruction: "click 10 20" });
    expect(submit.source).toBe("mock");
    expect(submit.data).toBeNull();
    expect(submit.error).toBe(MOCK_SESSION_DETAIL);
    const approve = await mockBridge.approveTask("a1", true);
    expect(approve.data).toBeNull();
    expect(approve.error).toBe(MOCK_SESSION_DETAIL);
    const stop = await mockBridge.stopTask("task-1");
    expect(stop.data).toBeNull();
    expect(stop.error).toBe(MOCK_SESSION_DETAIL);
    expect((await mockBridge.getSessionStatus()).data.simulated).toBe(true);
    expect((await mockBridge.getTaskStatus()).data).toBeNull();
    expect((await mockBridge.getTaskHistory()).data.entries).toEqual([]);
    expect((await mockBridge.listPendingApproval()).data).toBeNull();
    expect(typeof (await mockBridge.subscribeSessionState(() => {}))).toBe("function");
    expect(typeof (await mockBridge.subscribeSessionStep(() => {}))).toBe("function");
  });
});
