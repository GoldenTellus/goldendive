import { describe, expect, it } from "vitest";
import { App } from "./App";
import { MOCK_SESSION_DETAIL } from "./lib/session";
import { createMockSessionPanelState } from "./lib/sessionMock";
import { SessionRunPanelView } from "./components/session/SessionRunPanelView";
import {
  historyEntry,
  liveStatus,
  panel,
  pending,
  renderPanel,
  task,
} from "./test/sessionUiFixtures";

describe("Session / Run panel (SSR)", () => {
  it("renders pending approval Allow/Deny and never claims preview mock in Tauri", () => {
    const approval = pending();
    const state = panel({
      status: liveStatus({ state: "waiting_approval", activeTaskId: "task-7", activeStatus: "running", pendingApproval: approval }),
      currentTask: task({ status: "running", pending: approval, summary: "background · awaiting approval (type_text)", mode: "background" }),
      history: [historyEntry({ taskId: "task-7", status: "running", summary: "background · awaiting approval (type_text)" })],
    });
    const html = renderPanel(state);
    expect(html).toContain("Session / Run");
    expect(html).toContain('data-testid="session-approval"');
    expect(html).toContain("Approval required");
    expect(html).toContain("Allow once");
    expect(html).toContain("Deny");
    expect(html).toContain("type_text");
    expect(html).toContain("dangerous control name");
    expect(html).toContain("task-7");
    expect(html).toContain("Recent session history");
    expect(html).toContain("in-memory");
    expect(html).toContain("waiting_approval");
    expect(html).not.toContain(MOCK_SESSION_DETAIL);
    expect(html).not.toContain("Web preview mock");
  });

  it("renders done task steps, receipts and redacted errors clearly", () => {
    const html = renderPanel(
      panel({
        status: liveStatus({ activeTaskId: null }),
        currentTask: task(),
        history: [historyEntry()],
      }),
    );
    expect(html).toContain("task-7");
    expect(html).toContain("dry-run · 2 step(s): click, type_text");
    expect(html).toContain("click");
    expect(html).toContain("type_text");
    expect(html).toContain("dry-run");
    expect(html).toContain("route dry-run");
    expect(html).toContain("2 receipt(s)");
    expect(html).toContain("task-7");

    const failed = renderPanel(
      panel({
        currentTask: task({
          status: "error",
          error: { code: "confirmation_denied", message: "approval denied by user" },
          summary: "background · awaiting approval (type_text)",
        }),
      }),
    );
    expect(failed).toContain("confirmation_denied");
    expect(failed).toContain("approval denied by user");
  });

  it("renders helper-unavailable and structured 503 errors without fake success", () => {
    const status = liveStatus({
      state: "helper_unavailable",
      helperAvailable: false,
      liveProbe: true,
      helper: { ...liveStatus().helper, state: "unavailable", available: false, code: "unavailable", detail: "helper socket not found" },
      detail: "Helper socket unavailable (unavailable): helper socket not found",
    });
    const html = renderPanel(
      panel({
        status,
        error: "submit_task failed: helper socket not found",
        errorCode: "helper_unavailable",
        errorStatus: 503,
      }),
    );
    expect(html).toContain("helper_unavailable");
    expect(html).toContain("503");
    expect(html).toContain("helper socket not found");
    expect(html).toContain("Helper unavailable");
    expect(html).toContain("No session task yet");
    expect(html).not.toContain('data-testid="session-task-detail"');
  });

  it("renders web preview as an explicit disabled mock with no task", () => {
    const html = renderPanel(createMockSessionPanelState());
    expect(html).toContain(MOCK_SESSION_DETAIL);
    expect(html).toContain("Session controls are disabled");
    expect(html).toContain("mock preview");
    expect(html).toContain("disabled");
    expect(html).toContain("Session preview: no real task exists in web preview.");
  });

  it("renders live session://step events with op, effect, route, errorCode and wait outcome", () => {
    const html = renderPanel(
      panel({
        currentTask: task({ status: "running", summary: "background · running (click)" }),
        liveSteps: [
          {
            taskId: "task-7",
            event: "step_started",
            planId: "plan-1",
            stepId: "s1",
            op: "pointer.click",
            index: 0,
          },
          {
            taskId: "task-7",
            event: "step_finished",
            planId: "plan-1",
            stepId: "s1",
            op: "pointer.click",
            index: 0,
            effect: "confirmed",
            ok: true,
            route: "helper",
          },
          {
            taskId: "task-7",
            event: "step_retry",
            stepId: "s2",
            attempt: 1,
            errorCode: "element_not_found",
            backoffMs: 250,
          },
          {
            taskId: "task-7",
            event: "wait_finished",
            stepId: "s2",
            outcome: "timed_out",
          },
        ],
      }),
    );
    expect(html).toContain('data-testid="session-live-steps"');
    expect(html).toContain('aria-label="Live step progress"');
    expect(html).toContain('aria-label="Live step events"');
    expect(html).toContain("Live step events · task-7");
    expect(html).toContain("4/64");
    expect(html).toContain("pointer.click");
    expect(html).toContain("s1");
    expect(html).toContain("effect confirmed");
    expect(html).toContain("route helper");
    expect(html).toContain("error element_not_found");
    expect(html).toContain("attempt 1");
    expect(html).toContain("wait timed_out");
  });

  it("shows explicit drive consent and expired approval states", () => {
    const drive = renderPanel(
      panel({
        status: liveStatus({ defaultMode: "drive", modes: ["dry-run", "background", "drive"] }),
      }),
    );
    expect(drive).toContain("Explicit drive consent");
    expect(drive).toContain("consent required");
    expect(drive).toContain("Drive (explicit consent + confirmation)");

    const expired = renderPanel(
      panel({
        status: liveStatus({ state: "waiting_approval" }),
        currentTask: task({ status: "running", pending: pending({ expired: true, remainingMs: 0 }) }),
      }),
    );
    expect(expired).toContain("expired → deny");
    expect(expired).toContain("Approval expired");
  });
});
