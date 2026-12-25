import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createBridge, isTauriRuntime, type DesktopBridge } from "../lib/bridge";
import { createMockHelperLifecycleStatus } from "../lib/bridgeMock";
import {
  helperLifecycleUnavailable,
  type HelperLifecycleStatus,
} from "../lib/helperLifecycle";

export interface HelperLifecycleSnapshot {
  status: HelperLifecycleStatus;
  source: "tauri" | "mock";
  loading: boolean;
  busy: "idle" | "starting" | "stopping";
  error: string | null;
  errorCode: string | null;
  refresh: () => Promise<void>;
  start: (socketPath?: string) => Promise<boolean>;
  stop: () => Promise<boolean>;
}

function initialStatus(): HelperLifecycleStatus {
  if (isTauriRuntime()) {
    return helperLifecycleUnavailable("loading helper status", "loading", "helper_status");
  }
  return createMockHelperLifecycleStatus();
}

export function useHelperLifecycle(overrideBridge?: DesktopBridge): HelperLifecycleSnapshot {
  const bridge = useMemo(() => overrideBridge ?? createBridge(), [overrideBridge]);
  const [status, setStatus] = useState<HelperLifecycleStatus>(initialStatus);
  const [source, setSource] = useState<"tauri" | "mock">(() =>
    isTauriRuntime() ? "tauri" : "mock",
  );
  const [loading, setLoading] = useState(() => isTauriRuntime());
  const [busy, setBusy] = useState<"idle" | "starting" | "stopping">("idle");
  const [error, setError] = useState<string | null>(null);
  const [errorCode, setErrorCode] = useState<string | null>(null);
  const mounted = useRef(true);

  const refresh = useCallback(async () => {
    setLoading(true);
    const result = await bridge.getHelperStatus();
    if (!mounted.current) return;
    setLoading(false);
    setSource(result.source);
    setStatus(result.data);
    setError(result.error ?? null);
    setErrorCode(result.errorCode ?? null);
  }, [bridge]);

  const runAction = useCallback(
    async (
      nextBusy: "starting" | "stopping",
      work: () => Promise<{ data: HelperLifecycleStatus; source: "tauri" | "mock"; error?: string; errorCode?: string }>,
    ): Promise<boolean> => {
      setBusy(nextBusy);
      setError(null);
      setErrorCode(null);
      const result = await work();
      if (!mounted.current) return false;
      setBusy("idle");
      setSource(result.source);
      setStatus(result.data);
      if (result.error) {
        setError(result.error);
        setErrorCode(result.errorCode ?? "ipc_error");
        return false;
      }
      if (!result.data.ok) {
        setError(result.data.detail);
        setErrorCode(result.data.code);
        return false;
      }
      setError(null);
      setErrorCode(null);
      return true;
    },
    [],
  );

  const start = useCallback(
    (socketPath?: string) => runAction("starting", () => bridge.startHelper(socketPath)),
    [bridge, runAction],
  );

  const stop = useCallback(
    () => runAction("stopping", () => bridge.stopHelper()),
    [bridge, runAction],
  );

  useEffect(() => {
    mounted.current = true;
    void refresh();
    return () => {
      mounted.current = false;
    };
  }, [refresh]);

  return { status, source, loading, busy, error, errorCode, refresh, start, stop };
}
