import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AppVersionInfo,
  BackendStatus,
  BridgeSource,
  DesktopBridge,
  HelperHealth,
  PanelSpecDto,
  PermissionStatus,
  RelayState,
  createBridge,
  createMockBackendData,
} from "../lib/bridge";

export interface BackendSnapshot {
  loading: boolean;
  source: BridgeSource;
  error: string | null;
  status: BackendStatus;
  version: AppVersionInfo;
  helper: HelperHealth;
  relay: RelayState;
  permissions: PermissionStatus;
  specs: PanelSpecDto[];
  refreshingPermissions: boolean;
  refreshPermissions: () => Promise<void>;
  refreshAll: () => Promise<void>;
}

function initialSnapshot() {
  const mock = createMockBackendData();
  return {
    loading: true,
    source: mock.status.simulated ? ("mock" as BridgeSource) : ("tauri" as BridgeSource),
    error: null as string | null,
    status: mock.status,
    version: mock.version,
    helper: mock.helper,
    relay: mock.relay,
    permissions: mock.permissions,
    specs: mock.specs,
  };
}

export function useBackend(): BackendSnapshot {
  const bridge: DesktopBridge = useMemo(() => createBridge(), []);
  const [state, setState] = useState(initialSnapshot);
  const [refreshingPermissions, setRefreshingPermissions] = useState(false);
  const mounted = useRef(true);

  const refreshAll = useCallback(async () => {
    const [status, version, helper, relay, permissions, specs] = await Promise.all([
      bridge.getStatus(),
      bridge.getVersion(),
      bridge.getHelperHealth(),
      bridge.getRelayState(),
      bridge.getPermissionStatus(),
      bridge.getPanelSpecs(),
    ]);
    if (!mounted.current) return;
    const errors = [status, version, helper, relay, permissions, specs]
      .map((result) => result.error)
      .filter((error): error is string => Boolean(error));
    setState({
      loading: false,
      source: status.source,
      error: errors.length > 0 ? errors.join(" · ") : null,
      status: status.data,
      version: version.data,
      helper: helper.data,
      relay: relay.data,
      permissions: permissions.data,
      specs: specs.data,
    });
  }, [bridge]);

  const refreshPermissions = useCallback(async () => {
    setRefreshingPermissions(true);
    const result = await bridge.getPermissionStatus();
    if (!mounted.current) return;
    setRefreshingPermissions(false);
    setState((prev) => ({
      ...prev,
      permissions: result.data,
      source: result.source === "tauri" ? "tauri" : prev.source,
      error: result.error ?? prev.error,
    }));
  }, [bridge]);

  useEffect(() => {
    mounted.current = true;
    void refreshAll();
    return () => {
      mounted.current = false;
    };
  }, [refreshAll]);

  return { ...state, refreshingPermissions, refreshPermissions, refreshAll };
}
