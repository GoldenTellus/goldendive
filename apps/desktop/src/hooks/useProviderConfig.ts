import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createBridge, isTauriRuntime, type DesktopBridge } from "../lib/bridge";
import { createMockProviderConfigView } from "../lib/providerConfig";
import {
  providerConfigUnavailable,
  type ProviderConfigInput,
  type ProviderConfigView,
} from "../lib/providerConfig";

export interface ProviderConfigSnapshot {
  view: ProviderConfigView;
  source: "tauri" | "mock";
  loading: boolean;
  saving: boolean;
  error: string | null;
  errorCode: string | null;
  errorStatus: number | null;
  refresh: () => Promise<void>;
  save: (input: ProviderConfigInput) => Promise<boolean>;
}

function initialView(): ProviderConfigView {
  if (isTauriRuntime()) {
    return providerConfigUnavailable("loading provider config", "loading", "provider_config_get");
  }
  return createMockProviderConfigView();
}

export function useProviderConfig(overrideBridge?: DesktopBridge): ProviderConfigSnapshot {
  const bridge = useMemo(() => overrideBridge ?? createBridge(), [overrideBridge]);
  const [view, setView] = useState<ProviderConfigView>(initialView);
  const [source, setSource] = useState<"tauri" | "mock">(() =>
    isTauriRuntime() ? "tauri" : "mock",
  );
  const [loading, setLoading] = useState(() => isTauriRuntime());
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [errorCode, setErrorCode] = useState<string | null>(null);
  const [errorStatus, setErrorStatus] = useState<number | null>(null);
  const mounted = useRef(true);

  const applyFailure = useCallback((message: string, code: string | null, status: number | null) => {
    setError(message);
    setErrorCode(code);
    setErrorStatus(status);
  }, []);

  const refresh = useCallback(async () => {
    setLoading(true);
    const result = await bridge.getProviderConfig();
    if (!mounted.current) return;
    setLoading(false);
    setSource(result.source);
    setView(result.data);
    if (result.error) {
      applyFailure(result.error, result.errorCode ?? "ipc_error", result.errorStatus ?? null);
    } else if (result.data.error) {
      applyFailure(result.data.error, result.data.state === "invalid" ? "config_invalid" : null, null);
    } else {
      setError(null);
      setErrorCode(null);
      setErrorStatus(null);
    }
  }, [applyFailure, bridge]);

  const save = useCallback(
    async (input: ProviderConfigInput): Promise<boolean> => {
      setSaving(true);
      setError(null);
      setErrorCode(null);
      setErrorStatus(null);
      const result = await bridge.saveProviderConfig(input);
      if (!mounted.current) return false;
      setSaving(false);
      setSource(result.source);
      if (result.error) {
        applyFailure(result.error, result.errorCode ?? "ipc_error", result.errorStatus ?? null);
        return false;
      }
      setView(result.data);
      if (result.data.error) {
        applyFailure(result.data.error, "config_invalid", null);
        return false;
      }
      setError(null);
      setErrorCode(null);
      setErrorStatus(null);
      return !result.data.simulated;
    },
    [applyFailure, bridge],
  );

  useEffect(() => {
    mounted.current = true;
    void refresh();
    return () => {
      mounted.current = false;
    };
  }, [refresh]);

  return {
    view,
    source,
    loading,
    saving,
    error,
    errorCode,
    errorStatus,
    refresh,
    save,
  };
}
