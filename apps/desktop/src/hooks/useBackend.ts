import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AppVersionInfo,
  BackendStatus,
  BridgeData,
  BridgeSource,
  DesktopBridge,
  HelperHealth,
  PanelSpecDto,
  PermissionStatus,
  RelayState,
  createBridge,
  createMockBackendData,
  isTauriRuntime,
} from "../lib/bridge";
import { createMockPanelSnapshot, type PanelId, type PanelSnapshot } from "../lib/panelWindows";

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
  panels: PanelSnapshot;
  panelError: string | null;
  refreshingPermissions: boolean;
  refreshPermissions: () => Promise<void>;
  refreshAll: () => Promise<void>;
  openPanel: (kind: PanelId, monitor?: number) => Promise<void>;
  closePanel: (kind: PanelId) => Promise<void>;
  hidePanels: () => Promise<void>;
  setPanelClickThrough: (kind: PanelId, clickThrough: boolean) => Promise<void>;
}

function initialSnapshot() {
  const mock = createMockBackendData();
  return {
    loading: true,
    source: (isTauriRuntime() ? "tauri" : "mock") as BridgeSource,
    error: null as string | null,
    status: mock.status,
    version: mock.version,
    helper: mock.helper,
    relay: mock.relay,
    permissions: mock.permissions,
    specs: mock.specs,
    panels: createMockPanelSnapshot(),
    panelError: null as string | null,
  };
}

export function useBackend(): BackendSnapshot {
  const bridge: DesktopBridge = useMemo(() => createBridge(), []);
  const [state, setState] = useState(initialSnapshot);
  const [refreshingPermissions, setRefreshingPermissions] = useState(false);
  const mounted = useRef(true);

  const refreshAll = useCallback(async () => {
    const [status, version, helper, relay, permissions, specs, panels] = await Promise.all([
      bridge.getStatus(),
      bridge.getVersion(),
      bridge.getHelperHealth(),
      bridge.getRelayState(),
      bridge.getPermissionStatus(),
      bridge.getPanelSpecs(),
      bridge.getPanelState(),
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
      panels: panels.data,
      panelError: panels.error ?? null,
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

  const applyPanelResult = useCallback(
    async (run: () => Promise<BridgeData<PanelSnapshot>>) => {
      const result = await run();
      if (!mounted.current) return;
      if (result.source !== "tauri") {
        setState((prev) => ({
          ...prev,
          panelError: result.error ?? "Native panel windows require the Tauri desktop runtime.",
        }));
        return;
      }
      setState((prev) => ({
        ...prev,
        source: "tauri",
        panels: result.data,
        panelError: result.error ?? null,
      }));
    },
    [bridge],
  );

  const openPanel = useCallback(
    (kind: PanelId, monitor?: number) => applyPanelResult(() => bridge.openPanel(kind, monitor)),
    [applyPanelResult, bridge],
  );
  const closePanel = useCallback(
    (kind: PanelId) => applyPanelResult(() => bridge.closePanel(kind)),
    [applyPanelResult, bridge],
  );
  const hidePanels = useCallback(
    () => applyPanelResult(() => bridge.hidePanels()),
    [applyPanelResult, bridge],
  );
  const setPanelClickThrough = useCallback(
    (kind: PanelId, clickThrough: boolean) =>
      applyPanelResult(() => bridge.setPanelClickThrough(kind, clickThrough)),
    [applyPanelResult, bridge],
  );

  useEffect(() => {
    mounted.current = true;
    void refreshAll();
    return () => {
      mounted.current = false;
    };
  }, [refreshAll]);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void bridge
      .subscribePanelState((snapshot) => {
        if (cancelled || !mounted.current) return;
        setState((prev) => ({
          ...prev,
          source: "tauri",
          panels: snapshot,
          panelError: null,
        }));
      })
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [bridge]);

  return {
    ...state,
    refreshingPermissions,
    refreshPermissions,
    refreshAll,
    openPanel,
    closePanel,
    hidePanels,
    setPanelClickThrough,
  };
}
