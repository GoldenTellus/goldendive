import { useCallback, useEffect, useRef, useState } from "react";
import { Button, Select } from "glisse";
import { createBridge, isTauriRuntime, type BridgeSource } from "../../lib/bridge";
import {
  MOCK_TRACE_SETTINGS_DETAIL,
  summarizeTraceData,
  traceSettingsUnavailable,
  type TraceSettingsView,
} from "../../lib/traceSettings";
import { formatBytes } from "../../lib/memorySettings";
import { Card, EmptyState, Notice, StatusPill } from "../ui";
import { useI18n } from "../../hooks/useI18n";

interface PanelState {
  view: TraceSettingsView;
  source: BridgeSource;
  loading: boolean;
  error: string | null;
  limit: number;
}

const EMPTY_LIVE_VIEW: TraceSettingsView = {
  dir: "",
  exists: false,
  state: "missing",
  files: [],
  totalBytes: 0,
  events: [],
  truncated: false,
  error: null,
};

function initial(): PanelState {
  const live = isTauriRuntime();
  return {
    view: live
      ? EMPTY_LIVE_VIEW
      : traceSettingsUnavailable(MOCK_TRACE_SETTINGS_DETAIL, "mock", "traces_settings_get"),
    source: live ? "tauri" : "mock",
    loading: true,
    error: null,
    limit: 50,
  };
}

export function TraceSettingsPanel() {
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

  const refresh = useCallback(async (limit: number) => {
    const seq = ++requestSeq.current;
    setState((prev) => ({ ...prev, loading: true, error: null, limit }));
    const result = await createBridge().getTraceSettings(limit);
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
    void refresh(50);
  }, [refresh]);

  const { view, source, loading, error, limit } = state;
  const live = source === "tauri";
  return (
    <Card
      title={t("traces.title")}
      subtitle={t("traces.subtitle")}
      badge={
        <StatusPill tone={view.state === "ok" ? "info" : live ? "warn" : "neutral"}>
          {!live
            ? t("common.mockPreview")
            : loading
              ? t("common.loading")
              : t("traces.badge", { events: view.events.length, files: view.files.length })}
        </StatusPill>
      }
      testId="trace-settings-panel"
    >
      {!live ? <Notice tone="warn">{MOCK_TRACE_SETTINGS_DETAIL}</Notice> : null}
      {live && error ? <Notice tone="bad">{error}</Notice> : null}
      {live && view.state === "missing" && !error ? <Notice tone="info">{t("traces.missing")}</Notice> : null}
      {live && view.truncated ? <Notice tone="info">{t("traces.truncated")}</Notice> : null}
      <div className="gd-toolbar-row" style={{ marginTop: 10, alignItems: "center", gap: 10 }}>
        <Button size="sm" variant="glass" loading={loading} disabled={loading} onClick={() => void refresh(limit)}>
          {t("common.refreshStatus")}
        </Button>
        <Select
          aria-label={t("traces.limitAria")}
          value={String(limit)}
          items={[20, 50, 100].map((value) => ({ value: String(value), label: t("traces.limit", { count: value }) }))}
          onValueChange={(value) => {
            const next = Number(value);
            if ([20, 50, 100].includes(next)) void refresh(next);
          }}
        />
      </div>
      {view.dir ? <div className="gd-hint gd-mono">{view.dir}</div> : null}
      {view.files.length > 0 ? (
        <div className="gd-stack" style={{ marginTop: 10 }}>
          {view.files.map((file) => (
            <div key={file.name} className="gd-task-row-top">
              <div className="gd-task-title gd-mono">{file.name}</div>
              <StatusPill tone="neutral">{formatBytes(file.sizeBytes)}</StatusPill>
            </div>
          ))}
          <div className="gd-hint">{t("traces.totalBytes", { bytes: formatBytes(view.totalBytes) })}</div>
        </div>
      ) : null}
      {view.events.length === 0 ? (
        <EmptyState>{t("traces.empty")}</EmptyState>
      ) : (
        <div className="gd-stack" style={{ marginTop: 12 }} data-testid="trace-events">
          {view.events.map((event, index) => (
            <div key={`${event.runId}-${event.seq}-${index}`} className="gd-preview-card">
              <div className="gd-task-row-top">
                <div className="gd-task-title gd-mono">
                  {event.ts} · {event.kind}
                </div>
                <StatusPill tone="neutral">
                  {event.runId} · #{event.seq}
                </StatusPill>
              </div>
              <div className="gd-hint gd-mono" style={{ marginTop: 4 }}>
                {summarizeTraceData(event.data)}
              </div>
            </div>
          ))}
        </div>
      )}
      <div className="gd-hint" style={{ marginTop: 10 }}>{t("traces.limitation")}</div>
    </Card>
  );
}
