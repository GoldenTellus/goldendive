import { useCallback, useEffect, useRef, useState } from "react";
import { Button, Switch } from "glisse";
import { createBridge, isTauriRuntime, type BridgeData, type BridgeSource } from "../../lib/bridge";
import {
  MOCK_BROWSER_SETTINGS_DETAIL,
  browserSettingsUnavailable,
  enabledBrowserCount,
  type BrowserSettingsView,
} from "../../lib/browserSettings";
import { Card, Notice, StatusPill } from "../ui";
import { useI18n } from "../../hooks/useI18n";

interface PanelState {
  view: BrowserSettingsView;
  source: BridgeSource;
  loading: boolean;
  busy: boolean;
  error: string | null;
  errorCode: string | null;
}

const EMPTY_LIVE_VIEW: BrowserSettingsView = {
  configPath: "",
  failClosed: false,
  configError: null,
  configErrorCode: null,
  browsers: [],
  firstUseAck: false,
  firstUsePrompt: false,
  mcpBrowserControl: { granted: false, grantedAt: null },
};

function initial(): PanelState {
  const live = isTauriRuntime();
  return {
    view: live
      ? EMPTY_LIVE_VIEW
      : browserSettingsUnavailable(MOCK_BROWSER_SETTINGS_DETAIL, "mock", "browser_settings_get"),
    source: live ? "tauri" : "mock",
    loading: true,
    busy: false,
    error: null,
    errorCode: null,
  };
}

export function BrowserSettingsPanel() {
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

  const applyResult = useCallback(
    (prev: PanelState, result: BridgeData<BrowserSettingsView>, busy: boolean): PanelState => ({
      ...prev,
      view: result.data,
      source: result.source,
      loading: false,
      busy,
      error: result.error ?? null,
      errorCode: result.errorCode ?? result.data.configErrorCode ?? null,
    }),
    [],
  );

  const refresh = useCallback(async () => {
    const seq = ++requestSeq.current;
    setState((prev) => ({ ...prev, loading: true, error: null, errorCode: null }));
    const result = await createBridge().getBrowserSettings();
    if (!mounted.current || seq !== requestSeq.current) return;
    setState((prev) => applyResult(prev, result, prev.busy));
  }, [applyResult]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  async function mutate(run: () => Promise<BridgeData<BrowserSettingsView>>) {
    if (state.busy) return;
    const seq = ++requestSeq.current;
    setState((prev) => ({ ...prev, busy: true, error: null, errorCode: null }));
    const result = await run();
    if (!mounted.current || seq !== requestSeq.current) return;
    setState((prev) => applyResult(prev, result, false));
  }

  const { view, source, loading, busy, error, errorCode } = state;
  const live = source === "tauri";
  const controlsDisabled = !live || busy || loading || view.failClosed;
  const transportFailure =
    view.configErrorCode === "browser_settings_unavailable" ||
    view.configErrorCode === "ipc_error" ||
    view.configErrorCode === "not_loaded";
  const badge = !live
    ? t("common.mockPreview")
    : loading
      ? t("common.loading")
      : view.failClosed
        ? t("browsers.failClosed")
        : t("browsers.badge", { enabled: enabledBrowserCount(view), total: view.browsers.length });
  return (
    <Card
      title={t("browsers.title")}
      subtitle={t("browsers.subtitle")}
      badge={
        <StatusPill tone={view.failClosed && live ? "bad" : live ? "info" : "warn"}>{badge}</StatusPill>
      }
      testId="browser-settings-panel"
    >
      {!live ? <Notice tone="warn">{MOCK_BROWSER_SETTINGS_DETAIL}</Notice> : null}
      {live && view.failClosed ? (
        transportFailure ? (
          <Notice tone="bad">{t("browsers.unavailable")}</Notice>
        ) : (
          <Notice tone="bad">
            {t("browsers.failClosedNotice")} {view.configError ?? ""}
            {view.configErrorCode ? ` (${view.configErrorCode})` : ""}
          </Notice>
        )
      ) : null}
      {live && !view.failClosed && error ? (
        <Notice tone="bad">
          {errorCode ? <span className="gd-mono">{errorCode}: </span> : null}
          {error}
        </Notice>
      ) : null}
      {view.firstUsePrompt && !view.failClosed ? (
        <Notice tone="warn">
          {t("browsers.firstUse")}
          <div style={{ marginTop: 8 }}>
            <Button
              size="sm"
              variant="filled"
              disabled={controlsDisabled}
              loading={busy}
              onClick={() => void mutate(() => createBridge().ackBrowserFirstUse())}
            >
              {t("browsers.ack")}
            </Button>
          </div>
        </Notice>
      ) : null}
      <div className="gd-toolbar-row" style={{ marginTop: 10 }}>
        <Button size="sm" variant="glass" loading={loading} disabled={busy || loading} onClick={() => void refresh()}>
          {t("common.refreshStatus")}
        </Button>
        <StatusPill tone="neutral">{t("browsers.loopbackOnly")}</StatusPill>
      </div>
      {view.configPath ? <div className="gd-hint gd-mono">{view.configPath}</div> : null}
      <div className="gd-stack" style={{ marginTop: 12 }}>
        {view.browsers.map((browser) => (
          <div key={browser.id} className="gd-task-row-top" data-testid={`browser-${browser.id}`}>
            <div style={{ minWidth: 0 }}>
              <div className="gd-task-title">{browser.name}</div>
              <div className="gd-task-meta gd-mono">{browser.bundle}</div>
            </div>
            <div className="gd-button-row" style={{ alignItems: "center" }}>
              <StatusPill tone={browser.enabled ? "ok" : "neutral"}>
                {browser.enabled ? t("browsers.enabled") : t("browsers.disabled")}
              </StatusPill>
              <Switch
                aria-label={`${browser.name} ${t("browsers.controlAria")}`}
                checked={browser.enabled}
                disabled={controlsDisabled}
                onCheckedChange={(enabled) =>
                  void mutate(() => createBridge().setBrowserEnabled(browser.id, Boolean(enabled)))
                }
              />
            </div>
          </div>
        ))}
      </div>
      <div className="gd-preview-card" style={{ marginTop: 12 }}>
        <div className="gd-task-row-top">
          <div>
            <div className="gd-task-title">{t("browsers.mcpTitle")}</div>
            <div className="gd-hint">{t("browsers.mcpHint")}</div>
          </div>
          <div className="gd-button-row" style={{ alignItems: "center" }}>
            <StatusPill tone={view.mcpBrowserControl.granted ? "warn" : "ok"}>
              {view.mcpBrowserControl.granted ? t("browsers.granted") : t("browsers.notGranted")}
            </StatusPill>
            <Switch
              aria-label={t("browsers.mcpAria")}
              checked={view.mcpBrowserControl.granted}
              disabled={controlsDisabled}
              onCheckedChange={(granted) =>
                void mutate(() => createBridge().setBrowserMcpGrant(Boolean(granted)))
              }
            />
          </div>
        </div>
        {view.mcpBrowserControl.grantedAt ? (
          <div className="gd-hint gd-mono">{view.mcpBrowserControl.grantedAt}</div>
        ) : null}
      </div>
      <div className="gd-hint" style={{ marginTop: 10 }}>{t("browsers.limitation")}</div>
    </Card>
  );
}
