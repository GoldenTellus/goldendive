import { describe, expect, it } from "vitest";
import {
  SESSION_STATE_EVENT,
  SESSION_STEP_EVENT,
  type SessionStateEvent,
  type SessionStepEvent,
} from "./session";
import { createTauriBridge, type TauriInvoke } from "./bridge";
import { liveStatus, pendingApproval, task } from "../test/sessionFixtures";

describe("Tauri bridge session mapping", () => {
  it("maps session commands and args, returning live payloads unchanged", async () => {
    const calls: Array<{ command: string; args?: Record<string, unknown> }> = [];
    const status = liveStatus({ state: "waiting_approval", pendingApproval: pendingApproval() });
    const pendingTask = task({ status: "running", pending: pendingApproval() });
    const doneTask = task({ taskId: "task-2" });
    const history = { entries: [], limit: 32, count: 0, simulated: false };
    const invoke: TauriInvoke = async <T,>(command: string, args?: Record<string, unknown>): Promise<T> => {
      calls.push({ command, args });
      if (command === "session_status") return status as T;
      if (command === "submit_task") return pendingTask as T;
      if (command === "approve_task") return doneTask as T;
      if (command === "stop_task") return { stopped: true, task: doneTask } as T;
      if (command === "task_status") return doneTask as T;
      if (command === "task_history") return history as T;
      if (command === "list_pending_approval") return pendingApproval() as T;
      throw new Error(`unexpected ${command}`);
    };
    const bridge = createTauriBridge(invoke);
    expect((await bridge.getSessionStatus()).data.state).toBe("waiting_approval");

    const submit = await bridge.submitTask({
      instruction: "click 10 20",
      apps: ["Safari"],
      mode: "background",
      maxTurns: 5,
      maxSeconds: 60,
      approve: "acts",
      approvalSeconds: 30,
      driveConsent: false,
    });
    expect(submit.data?.taskId).toBe("task-1");
    expect(submit.error).toBeUndefined();

    expect((await bridge.approveTask("task-1-approval-1", true)).data?.taskId).toBe("task-2");
    const stop = await bridge.stopTask("task-1");
    expect(stop.data?.stopped).toBe(true);
    expect((await bridge.getTaskStatus("task-2")).data?.taskId).toBe("task-2");
    expect((await bridge.getTaskHistory()).data.limit).toBe(32);
    expect((await bridge.listPendingApproval()).data?.approvalId).toBe("task-1-approval-1");

    expect(calls).toEqual([
      { command: "session_status", args: undefined },
      {
        command: "submit_task",
        args: {
          instruction: "click 10 20",
          apps: ["Safari"],
          mode: "background",
          maxTurns: 5,
          maxSeconds: 60,
          approve: "acts",
          approvalSeconds: 30,
          driveConsent: false,
        },
      },
      { command: "approve_task", args: { approvalId: "task-1-approval-1", approved: true } },
      { command: "stop_task", args: { taskId: "task-1" } },
      { command: "task_status", args: { taskId: "task-2" } },
      { command: "task_history", args: undefined },
      { command: "list_pending_approval", args: undefined },
    ]);
  });

  it("surfaces structured 503 SessionError codes/status without mock fallback", async () => {
    const bridge = createTauriBridge(async <T,>(command: string): Promise<T> => {
      if (command === "session_status") {
        throw { status: 503, code: "helper_unavailable", message: "helper socket not found" };
      }
      if (command === "submit_task") {
        throw JSON.stringify({ status: 503, code: "planner_unavailable", message: "no planner" });
      }
      throw new Error(`unexpected ${command}`);
    });
    const status = await bridge.getSessionStatus();
    expect(status.source).toBe("tauri");
    expect(status.error).toContain("helper socket not found");
    expect(status.errorCode).toBe("helper_unavailable");
    expect(status.errorStatus).toBe(503);
    expect(status.data.state).toBe("unavailable");
    expect(status.data.simulated).toBe(false);
    expect(status.data.liveProbe).toBe(false);
    expect(status.data.helper.code).toBe("ipc_error");
    expect(status.data.helperAvailable).toBe(false);
    expect(status.data.detail).toContain("helper socket not found");

    const submit = await bridge.submitTask({ instruction: "click 10 20" });
    expect(submit.data).toBeNull();
    expect(submit.error).toContain("no planner");
    expect(submit.errorCode).toBe("planner_unavailable");
    expect(submit.errorStatus).toBe(503);

    const history = await bridge.getTaskHistory();
    expect(history.errorCode).toBeUndefined();
    expect(history.data.entries).toEqual([]);
  });

  it("subscribes to session://state events and unsubscribes", async () => {
    const listeners: Array<{ event: string; handler: (event: { payload: SessionStateEvent }) => void }> = [];
    let unlistened = 0;
    const bridge = createTauriBridge(
      async () => {
        throw new Error("unused");
      },
      async <T,>(event: string, handler: (event: { payload: T }) => void): Promise<() => void> => {
        listeners.push({ event, handler: handler as (event: { payload: SessionStateEvent }) => void });
        return () => {
          unlistened += 1;
        };
      },
    );
    const received: SessionStateEvent[] = [];
    const unsubscribe = await bridge.subscribeSessionState((event) => received.push(event));
    expect(listeners).toHaveLength(1);
    expect(listeners[0].event).toBe(SESSION_STATE_EVENT);
    const payload: SessionStateEvent = {
      status: liveStatus(),
      currentTask: task(),
      history: [],
    };
    listeners[0].handler({ payload });
    expect(received).toHaveLength(1);
    expect(received[0].currentTask?.taskId).toBe("task-1");
    unsubscribe();
    expect(unlistened).toBe(1);
  });

  it("subscribes to session://step events and delivers step payloads", async () => {
    const listeners: Array<{ event: string; handler: (event: { payload: SessionStepEvent }) => void }> = [];
    let unlistened = 0;
    const bridge = createTauriBridge(
      async () => {
        throw new Error("unused");
      },
      async <T,>(event: string, handler: (event: { payload: T }) => void): Promise<() => void> => {
        listeners.push({ event, handler: handler as (event: { payload: SessionStepEvent }) => void });
        return () => {
          unlistened += 1;
        };
      },
    );
    const received: SessionStepEvent[] = [];
    const unsubscribe = await bridge.subscribeSessionStep((event) => received.push(event));
    expect(listeners).toHaveLength(1);
    expect(listeners[0].event).toBe(SESSION_STEP_EVENT);
    const payload: SessionStepEvent = {
      taskId: "task-1",
      event: "step_finished",
      stepId: "s1",
      op: "pointer.click",
      index: 0,
      effect: "confirmed",
      ok: true,
      route: "helper",
    };
    listeners[0].handler({ payload });
    expect(received).toHaveLength(1);
    expect(received[0].taskId).toBe("task-1");
    expect(received[0].op).toBe("pointer.click");
    expect(received[0].effect).toBe("confirmed");
    unsubscribe();
    expect(unlistened).toBe(1);
  });

  it("treats a failing session://step listen as a no-op unlisten", async () => {
    const bridge = createTauriBridge(
      async () => {
        throw new Error("unused");
      },
      async () => {
        throw new Error("event listen denied");
      },
    );
    const unsubscribe = await bridge.subscribeSessionStep(() => {});
    expect(typeof unsubscribe).toBe("function");
    expect(() => unsubscribe()).not.toThrow();
  });
});
