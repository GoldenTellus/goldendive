import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createBridge, isTauriRuntime, type DesktopBridge } from "../lib/bridge";
import type { BridgeData } from "../lib/bridgeTypes";
import type { SessionPanelState, SessionStepEvent, SubmitTaskInput } from "../lib/session";
import { liveStepsReducer } from "../lib/sessionSteps";
import { createMockSessionPanelState } from "../lib/sessionMock";

export interface SessionSnapshot extends SessionPanelState {
  liveSteps: SessionStepEvent[];
  refresh: () => Promise<void>;
  submit: (input: SubmitTaskInput) => Promise<boolean>;
  approve: (approvalId: string, approved: boolean) => Promise<boolean>;
  stop: (taskId?: string) => Promise<boolean>;
}

function initialState(): SessionPanelState {
  const mock = createMockSessionPanelState();
  if (isTauriRuntime()) return { ...mock, source: "tauri", loading: true };
  return mock;
}

function firstError(results: Array<BridgeData<unknown> | undefined>) {
  return results.find((result) => result?.error) ?? null;
}

export function useSession(overrideBridge?: DesktopBridge): SessionSnapshot {
  const bridge = useMemo(() => overrideBridge ?? createBridge(), [overrideBridge]);
  const [state, setState] = useState<SessionPanelState>(initialState);
  const mounted = useRef(true);

  const refresh = useCallback(async () => {
    const [status, task, history] = await Promise.all([
      bridge.getSessionStatus(),
      bridge.getTaskStatus(),
      bridge.getTaskHistory(),
    ]);
    if (!mounted.current) return;
    const failed = firstError([status, task, history]);
    setState((prev) => ({
      ...prev,
      loading: false,
      source: status.source,
      error: failed?.error ?? null,
      errorCode: failed?.errorCode ?? null,
      errorStatus: failed?.errorStatus ?? null,
      status: status.data,
      currentTask: task.error ? prev.currentTask : task.data,
      history: history.error ? prev.history : history.data.entries,
      historyLimit: history.error ? prev.historyLimit : history.data.limit,
    }));
  }, [bridge]);

  const runAction = useCallback(
    async <T,>(
      busy: SessionPanelState["busy"],
      work: () => Promise<BridgeData<T>>,
      apply: (data: T) => Partial<SessionPanelState>,
    ): Promise<boolean> => {
      setState((prev) => ({ ...prev, busy, error: null, errorCode: null, errorStatus: null }));
      const result = await work();
      if (!mounted.current) return false;
      if (result.error) {
        setState((prev) => ({
          ...prev,
          busy: "idle",
          source: result.source,
          error: result.error ?? "session command failed",
          errorCode: result.errorCode ?? null,
          errorStatus: result.errorStatus ?? null,
        }));
        void refresh();
        return false;
      }
      setState((prev) => ({
        ...prev,
        busy: "idle",
        source: result.source,
        error: null,
        errorCode: null,
        errorStatus: null,
        ...apply(result.data),
      }));
      void refresh();
      return true;
    },
    [refresh],
  );

  const submit = useCallback(
    (input: SubmitTaskInput) => {
      setState((prev) => ({
        ...prev,
        liveSteps: liveStepsReducer(prev.liveSteps, { type: "reset" }),
      }));
      return runAction(
        "submitting",
        () => bridge.submitTask(input),
        (task) => (task ? { currentTask: task } : {}),
      );
    },
    [bridge, runAction],
  );

  const approve = useCallback(
    (approvalId: string, approved: boolean) =>
      runAction(
        "approving",
        () => bridge.approveTask(approvalId, approved),
        (task) => (task ? { currentTask: task } : {}),
      ),
    [bridge, runAction],
  );

  const stop = useCallback(
    (taskId?: string) =>
      runAction(
        "stopping",
        () => bridge.stopTask(taskId),
        (result) => (result?.task ? { currentTask: result.task } : {}),
      ),
    [bridge, runAction],
  );

  useEffect(() => {
    mounted.current = true;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    let unlistenStep: (() => void) | undefined;
    void bridge
      .subscribeSessionState((event) => {
        if (cancelled || !mounted.current) return;
        setState((prev) => ({
          ...prev,
          source: "tauri",
          loading: false,
          error: null,
          errorCode: null,
          errorStatus: null,
          status: event.status,
          currentTask: event.currentTask,
          history: event.history,
          historyLimit: prev.historyLimit,
        }));
      })
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      });
    void bridge
      .subscribeSessionStep((event) => {
        if (cancelled || !mounted.current) return;
        setState((prev) => ({
          ...prev,
          source: "tauri",
          loading: false,
          liveSteps: liveStepsReducer(prev.liveSteps, { type: "append", event }),
        }));
      })
      .then((fn) => {
        if (cancelled) fn();
        else unlistenStep = fn;
      });
    void refresh();
    return () => {
      cancelled = true;
      mounted.current = false;
      unlisten?.();
      unlistenStep?.();
    };
  }, [bridge, refresh]);

  return { ...state, refresh, submit, approve, stop };
}
