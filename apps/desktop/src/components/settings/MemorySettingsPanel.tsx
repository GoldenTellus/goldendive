import { useCallback, useEffect, useRef, useState } from "react";
import { Button, Checkbox } from "glisse";
import { createBridge, isTauriRuntime, type BridgeData, type BridgeSource } from "../../lib/bridge";
import {
  MOCK_MEMORY_SETTINGS_DETAIL,
  formatBytes,
  memoryActionUnavailable,
  memorySettingsUnavailable,
  type MemoryActionView,
  type MemorySettingsView,
} from "../../lib/memorySettings";
import { Card, Notice, StatusPill } from "../ui";
import { useI18n } from "../../hooks/useI18n";

interface PanelState {
  view: MemorySettingsView;
  source: BridgeSource;
  loading: boolean;
  busy: boolean;
  confirmClear: boolean;
  error: string | null;
  lastAction: MemoryActionView | null;
}

const EMPTY_LIVE_VIEW: MemorySettingsView = {
  path: "",
  exists: false,
  state: "missing",
  ttlDays: 7,
  maxBytes: 256 * 1024 * 1024,
  tables: [],
  totalRows: 0,
  totalBytes: 0,
  error: null,
};

function initial(): PanelState {
  const live = isTauriRuntime();
  return {
    view: live
      ? EMPTY_LIVE_VIEW
      : memorySettingsUnavailable(MOCK_MEMORY_SETTINGS_DETAIL, "mock", "memory_settings_get"),
    source: live ? "tauri" : "mock",
    loading: true,
    busy: false,
    confirmClear: false,
    error: null,
    lastAction: null,
  };
}

export function MemorySettingsPanel() {
  const { t } = useI18n();
  const [state, setState] = useState<PanelState>(initial);
  const mounted = useRef(true);
  const requestSeq = useRef(0);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const refresh = useCallback(async () => {
    const seq = ++requestSeq.current;
    setState((prev) => ({ ...prev, loading: true, error: null }));
    const result = await createBridge().getMemorySettings();
    if (!mounted.current || seq !== requestSeq.current) return;
    setState((prev) => ({
      ...prev,
      view: result.data,
      source: result.source,
      loading: false,
      error: result.error ?? result.data.error ?? null,
    }));
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  async function runAction(
    run: () => Promise<BridgeData<MemoryActionView>>,
  ) {
    if (state.busy) return;
    const seq = ++requestSeq.current;
    setState((prev) => ({ ...prev, busy: true, error: null }));
    const result = await run();
    if (!mounted.current || seq !== requestSeq.current) return;
    setState((prev) => ({
      ...prev,
      view: result.data.view,
      source: result.source,
      busy: false,
      confirmClear: result.error ? prev.confirmClear : false,
      error: result.error ?? result.data.view.error ?? null,
      lastAction: result.error ? prev.lastAction : result.data,
    }));
  }

  const { view, source, loading, busy, confirmClear, error, lastAction } = state;
  const live = source === "tauri";
  const controlsDisabled = !live || busy || loading || view.state === "unavailable";
  const runDisabled = controlsDisabled || view.state === "invalid";
  const badge = !live
    ? t("common.mockPreview")
    : loading
      ? t("common.loading")
      : view.state === "ok"
        ? t("memory.badgeRows", { rows: view.totalRows, bytes: formatBytes(view.totalBytes) })
        : view.state;
  return (
    <Card
      title={t("memory.title")}
      subtitle={t("memory.subtitle")}
      badge={<StatusPill tone={view.state === "ok" ? "info" : live ? "warn" : "neutral"}>{badge}</StatusPill>}
      testId="memory-settings-panel"
    >
      {!live ? <Notice tone="warn">{MOCK_MEMORY_SETTINGS_DETAIL}</Notice> : null}
      {live && error ? <Notice tone="bad">{error}</Notice> : null}
      {live && view.state !== "ok" && view.state !== "unavailable" && !error ? (
        <Notice tone="info">{view.state === "missing" ? t("memory.missingNotice") : view.state}</Notice>
      ) : null}
      {live && view.state === "ok" ? (
        <Notice tone="info">{t("memory.policyLine", { ttlDays: view.ttlDays, max: formatBytes(view.maxBytes) })}</Notice>
      ) : null}
      {lastAction ? (
        <Notice tone="ok">
          {t("memory.lastAction", {
            tasks: lastAction.tasks,
            files: lastAction.files,
            history: lastAction.historyItems,
            blobs: lastAction.historyBlobs,
            total: lastAction.total,
          })}
        </Notice>
      ) : null}
      <div className="gd-toolbar-row" style={{ marginTop: 10 }}>
        <Button size="sm" variant="glass" loading={loading} disabled={busy || loading} onClick={() => void refresh()}>
          {t("common.refreshStatus")}
        </Button>
        <Button
          size="sm"
          variant="glass"
          disabled={runDisabled || busy}
          loading={busy && lastAction === null}
          onClick={() => void runAction(() => createBridge().gcMemory())}
        >
          {t("memory.gc")}
        </Button>
      </div>
      {view.path ? <div className="gd-hint gd-mono">{view.path}</div> : null}
      {view.tables.length > 0 ? (
        <div className="gd-stack" style={{ marginTop: 12 }}>
          {view.tables.map((table) => (
            <div key={table.name} className="gd-task-row-top" data-testid={`memory-table-${table.name}`}>
              <div className="gd-task-title gd-mono">{table.name}</div>
              <div className="gd-button-row">
                <StatusPill tone="neutral">{t("memory.tableRows", { rows: table.rows })}</StatusPill>
                <StatusPill tone="neutral">{formatBytes(table.bytes)}</StatusPill>
              </div>
            </div>
          ))}
        </div>
      ) : null}
      <div className="gd-preview-card" style={{ marginTop: 12 }}>
        <label className="gd-inline-switch" style={{ alignItems: "flex-start" }}>
          <Checkbox
            aria-label={t("memory.confirmAria")}
            checked={confirmClear}
            disabled={runDisabled || busy}
            onCheckedChange={(value) => setState((prev) => ({ ...prev, confirmClear: Boolean(value) }))}
          />
          <span>{t("memory.confirm")}</span>
        </label>
        <div className="gd-button-row" style={{ marginTop: 8 }}>
          <Button
            size="sm"
            variant="filled"
            disabled={runDisabled || busy || !confirmClear}
            loading={busy}
            onClick={() => void runAction(() => createBridge().clearMemory(true))}
          >
            {t("memory.clear")}
          </Button>
          <StatusPill tone={confirmClear ? "warn" : "neutral"}>
            {confirmClear ? t("memory.confirmArmed") : t("memory.confirmIdle")}
          </StatusPill>
        </div>
      </div>
      <div className="gd-hint" style={{ marginTop: 10 }}>{t("memory.limitation")}</div>
    </Card>
  );
}
