import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Button } from "glisse";
import { createBridge, isTauriRuntime, type BridgeSource } from "../../lib/bridge";
import {
  DEFAULT_CONNECTED_AGENTS_ENDPOINT,
  MOCK_CONNECTED_AGENTS_DETAIL,
  connectedAgentsUnavailable,
  presetKindLabelKey,
  type ConnectedAgentsView,
} from "../../lib/connectedAgents";
import { Card, EmptyState, Notice, Row, StatusPill } from "../ui";
import { useI18n } from "../../hooks/useI18n";

type KindFilter = "all" | "desktop" | "cli";

interface PanelState {
  view: ConnectedAgentsView;
  source: BridgeSource;
  loading: boolean;
  error: string | null;
}

function emptyLiveView(): ConnectedAgentsView {
  return {
    endpoint: DEFAULT_CONNECTED_AGENTS_ENDPOINT,
    port: 18790,
    service: {
      state: "unavailable",
      available: false,
      code: "not_probed",
      simulated: false,
      liveProbe: false,
      detail: "not probed yet",
      host: "127.0.0.1",
      port: 18790,
      status: null,
      version: null,
      server: null,
      sessions: null,
    },
    presets: [],
    usage: [],
    usageTracked: false,
    usageError: null,
    note: "",
  };
}

function initial(): PanelState {
  const live = isTauriRuntime();
  return {
    view: live
      ? emptyLiveView()
      : connectedAgentsUnavailable(MOCK_CONNECTED_AGENTS_DETAIL, "mock", "connected_agents_get"),
    source: live ? "tauri" : "mock",
    loading: true,
    error: null,
  };
}

export interface ConnectedAgentsContentProps {
  view: ConnectedAgentsView;
  source: BridgeSource;
  loading: boolean;
  error: string | null;
  onRefresh: () => void;
}

export function ConnectedAgentsContent({
  view,
  source,
  loading,
  error,
  onRefresh,
}: ConnectedAgentsContentProps) {
  const { t } = useI18n();
  const live = source === "tauri";
  const [filter, setFilter] = useState<KindFilter>("all");
  const [copied, setCopied] = useState<{ key: string; ok: boolean } | null>(null);

  const counts = useMemo(
    () => ({
      all: view.presets.length,
      desktop: view.presets.filter((preset) => preset.kind !== "cli").length,
      cli: view.presets.filter((preset) => preset.kind === "cli").length,
    }),
    [view.presets],
  );
  const presets = useMemo(() => {
    if (filter === "all") return view.presets;
    if (filter === "cli") return view.presets.filter((preset) => preset.kind === "cli");
    return view.presets.filter((preset) => preset.kind !== "cli");
  }, [filter, view.presets]);

  async function copy(key: string, value: string) {
    try {
      await navigator.clipboard.writeText(value);
      setCopied({ key, ok: true });
    } catch {
      setCopied({ key, ok: false });
    }
  }

  function copyPill(key: string) {
    if (copied?.key !== key) return null;
    return (
      <StatusPill tone={copied.ok ? "ok" : "bad"}>
        {copied.ok ? t("connectedAgents.copied") : t("connectedAgents.copyFailed")}
      </StatusPill>
    );
  }

  const filters: { id: KindFilter; label: string; count: number }[] = [
    { id: "all", label: t("connectedAgents.filter.all"), count: counts.all },
    { id: "desktop", label: t("connectedAgents.filter.desktop"), count: counts.desktop },
    { id: "cli", label: t("connectedAgents.filter.cli"), count: counts.cli },
  ];

  return (
    <Card
      title={t("connectedAgents.title")}
      subtitle={t("connectedAgents.subtitle")}
      badge={
        <StatusPill tone={view.service.available ? "ok" : live ? "warn" : "neutral"}>
          {!live
            ? t("common.mockPreview")
            : loading
              ? t("common.loading")
              : view.service.available
                ? t("connectedAgents.serviceOk")
                : t("connectedAgents.serviceUnavailable")}
        </StatusPill>
      }
      testId="connected-agents-panel"
    >
      {!live ? <Notice tone="warn">{MOCK_CONNECTED_AGENTS_DETAIL}</Notice> : null}
      {live && error ? <Notice tone="bad">{error}</Notice> : null}
      <Row label={t("connectedAgents.endpoint")} hint={t("connectedAgents.endpointHint")}>
        <span className="gd-mono">{view.endpoint}</span>
        <Button size="sm" variant="glass" onClick={() => void copy("endpoint", view.endpoint)}>
          {t("connectedAgents.copyEndpoint")}
        </Button>
        {copyPill("endpoint")}
      </Row>
      <Row label={t("connectedAgents.service")} hint={view.service.detail}>
        <StatusPill tone={view.service.available ? "ok" : live ? "warn" : "neutral"}>
          {view.service.state}
        </StatusPill>
        {view.service.liveProbe ? <StatusPill tone="info">{t("connectedAgents.liveProbe")}</StatusPill> : null}
        {view.service.version ? (
          <StatusPill tone="neutral">{t("connectedAgents.serviceVersion", { version: view.service.version })}</StatusPill>
        ) : null}
        {view.service.sessions !== null ? (
          <StatusPill tone="neutral">{t("connectedAgents.serviceSessions", { sessions: view.service.sessions })}</StatusPill>
        ) : null}
      </Row>
      <div className="gd-hint" style={{ marginTop: 6 }}>
        {t("connectedAgents.probeHint")}
      </div>
      <div className="gd-toolbar-row" style={{ marginTop: 10, alignItems: "center", gap: 10, flexWrap: "wrap" }}>
        <Button size="sm" variant="glass" loading={loading} disabled={loading} onClick={onRefresh}>
          {t("common.refreshStatus")}
        </Button>
        {filters.map((item) => (
          <Button
            key={item.id}
            size="sm"
            variant={filter === item.id ? "filled" : "glass"}
            aria-pressed={filter === item.id}
            onClick={() => setFilter(item.id)}
          >
            {`${item.label} (${item.count})`}
          </Button>
        ))}
      </div>
      {presets.length === 0 ? (
        <EmptyState>{!live ? t("connectedAgents.mockEmpty") : t("connectedAgents.empty")}</EmptyState>
      ) : (
        <div className="gd-stack" style={{ marginTop: 12 }} data-testid="agent-presets">
          {presets.map((preset) => (
            <div
              key={preset.id}
              className="gd-preview-card"
              data-testid={`agent-preset-${preset.id}`}
              data-upstream-verified={String(preset.verifiedUpstream)}
            >
              <div className="gd-task-row-top">
                <div className="gd-task-title">{preset.name}</div>
                <div className="gd-button-row">
                  <StatusPill tone="neutral">{t(presetKindLabelKey(preset.kind))}</StatusPill>
                  {preset.verifiedUpstream ? (
                    <StatusPill tone="info">{t("connectedAgents.upstreamVerified")}</StatusPill>
                  ) : null}
                  {!preset.detects ? <StatusPill tone="warn">{t("connectedAgents.notDetected")}</StatusPill> : null}
                </div>
              </div>
              <div className="gd-hint" style={{ marginTop: 4 }}>
                {preset.summary}
              </div>
              {preset.configPath ? (
                <div className="gd-hint gd-mono" style={{ marginTop: 4 }}>
                  {t("connectedAgents.configPath")}: {preset.configPath}
                </div>
              ) : null}
              {preset.bundleId ? (
                <div className="gd-hint gd-mono" style={{ marginTop: 2 }}>
                  {t("connectedAgents.bundleId")}: {preset.bundleId}
                </div>
              ) : null}
              {preset.handSteps.length > 0 ? (
                <div style={{ marginTop: 6 }}>
                  <div className="gd-hint">{t("connectedAgents.handSteps")}</div>
                  <ol className="gd-hint" style={{ margin: "4px 0 0 18px", padding: 0 }}>
                    {preset.handSteps.map((step, index) => (
                      <li key={`${preset.id}-step-${index}`}>{step}</li>
                    ))}
                  </ol>
                </div>
              ) : null}
              {preset.snippet ? (
                <pre
                  className="gd-hint gd-mono"
                  style={{ whiteSpace: "pre-wrap", maxHeight: 180, overflow: "auto", marginTop: 8 }}
                >
                  {preset.snippet}
                </pre>
              ) : null}
              <div className="gd-button-row" style={{ marginTop: 8 }}>
                <Button size="sm" variant="glass" onClick={() => void copy(`prompt-${preset.id}`, preset.prompt)}>
                  {t("connectedAgents.copyPrompt")}
                </Button>
                {preset.snippet ? (
                  <Button size="sm" variant="glass" onClick={() => void copy(`snippet-${preset.id}`, preset.snippet ?? "")}>
                    {t("connectedAgents.copySnippet")}
                  </Button>
                ) : null}
                {copyPill(`prompt-${preset.id}`)}
                {copyPill(`snippet-${preset.id}`)}
              </div>
              {preset.pasteHint ? (
                <div className="gd-hint" style={{ marginTop: 4 }}>
                  {preset.pasteHint}
                </div>
              ) : null}
              <details style={{ marginTop: 6 }}>
                <summary className="gd-hint">{t("connectedAgents.prompt")}</summary>
                <pre className="gd-hint gd-mono" style={{ whiteSpace: "pre-wrap", marginTop: 4 }}>
                  {preset.prompt}
                </pre>
              </details>
            </div>
          ))}
        </div>
      )}
      <section aria-label={t("connectedAgents.activity")} style={{ marginTop: 12 }}>
        <div className="gd-card-title" style={{ marginBottom: 6 }}>
          {t("connectedAgents.activity")}
        </div>
        {view.usageError ? (
          <Notice tone="bad">{t("connectedAgents.usageError", { error: view.usageError })}</Notice>
        ) : null}
        {!view.usageTracked ? (
          <Notice tone="info">{t("connectedAgents.activityNotTracked")}</Notice>
        ) : view.usage.length === 0 ? (
          <Notice tone="info">{t("connectedAgents.activityEmpty")}</Notice>
        ) : (
          <div className="gd-stack" data-testid="connected-agent-usage">
            {view.usage.map((item) => {
              const preset = view.presets.find((candidate) => candidate.id === item.client);
              return (
                <div key={item.client} className="gd-task-row-top" data-testid={`agent-usage-${item.client}`}>
                  <div className="gd-task-title">{preset?.name ?? item.client}</div>
                  <div className="gd-button-row">
                    <StatusPill tone={item.failures > 0 ? "warn" : "ok"}>
                      {t("connectedAgents.usageCount", { calls: item.calls, failures: item.failures })}
                    </StatusPill>
                    <StatusPill tone="neutral">
                      {t("connectedAgents.lastSeen", {
                        time: new Date(item.lastSeen * 1000).toISOString().replace("T", " ").slice(0, 19),
                      })}
                    </StatusPill>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>
      <div className="gd-hint" style={{ marginTop: 10 }}>
        {t("connectedAgents.limitation")}
      </div>
      {view.note ? (
        <div className="gd-hint gd-mono" style={{ marginTop: 6 }}>
          {view.note}
        </div>
      ) : null}
    </Card>
  );
}

export function ConnectedAgentsPanel() {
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
    const result = await createBridge().getConnectedAgents();
    if (!mounted.current || seq !== requestSeq.current) return;
    setState({
      view: result.data,
      source: result.source,
      loading: false,
      error: result.error ?? null,
    });
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  return (
    <ConnectedAgentsContent
      view={state.view}
      source={state.source}
      loading={state.loading}
      error={state.error}
      onRefresh={() => void refresh()}
    />
  );
}
