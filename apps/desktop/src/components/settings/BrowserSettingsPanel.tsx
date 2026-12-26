import { useCallback, useEffect, useState } from "react";
import { Button, Switch } from "glisse";
import { createBridge, type BridgeSource } from "../../lib/bridge";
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
}

const initial = (): PanelState => ({
  view: browserSettingsUnavailable("not loaded", "not_loaded", "browser_settings_get"),
  source: "mock",
  loading: true,
  busy: false,
  error: null,
});

export function BrowserSettingsPanel() {
  const { t } = useI18n();
  const [state, setState] = useState<PanelState>(initial);

  const refresh = useCallback(async () => {
    setState((prev) => ({ ...prev, loading: true, error: null }));
    const result = await createBridge().getBrowserSettings();
    setState((prev) => ({
      ...prev,
      view: result.data,
      source: result.source,
      loading: false,
      error: result.error ?? null,
    }));
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  async function mutate(run: () => Promise<{ data: BrowserSettingsView; source: BridgeSource; error?: string }>) {
    setState((prev) => ({ ...prev, busy: true, error: null }));
    const result = await run();
    setState((prev) => ({
      ...prev,
      view: result.data,
      source: result.source,
      busy: false,
      error: result.error ?? null,
    }));
  }

  const { view, source, loading, busy, error } = state;
  const live = source === "tauri";
  const controlsDisabled = !live || busy || loading || view.failClosed;
  return (
    <Card
      title={t("browsers.title")}
      subtitle={t("browsers.subtitle")}
      badge={
        <StatusPill tone={view.failClosed ? "bad" : live ? "info" : "warn"}>
          {view.failClosed
            ? t("browsers.failClosed")
            : t("browsers.badge", { enabled: enabledBrowserCount(view), total: view.browsers.length })}
        </StatusPill>
      }
      testId="browser-settings-panel"
    >
      {!live ? (
        <Notice tone="warn">
          {source === "mock" ? MOCK_BROWSER_SETTINGS_DETAIL : error ?? t("browsers.unavailable")}
        </Notice>
      ) : null}
      {view.failClosed && live ? (
        <Notice tone="bad">
          {t("browsers.failClosedNotice")} {view.configError ?? ""} ({view.configErrorCode ?? "unknown"})
        </Notice>
      ) : null}
      {error && live ? <Notice tone="bad">{error}</Notice> : null}
      {view.firstUsePrompt ? (
        <Notice tone="warn">
          {t("browsers.firstUse")}
          <div style={{ marginTop: 8 }}>
            <Button
              size="sm"
              variant="filled"
              disabled={controlsDisabled && !view.failClosed}
              loading={busy}
              onClick={() => void mutate(() => createBridge().ackBrowserFirstUse())}
            >
              {t("browsers.ack")}
            </Button>
          </div>
        </Notice>
      ) : null}
      <div className="gd-toolbar-row" style={{ marginTop: 10 }}>
        <Button size="sm" variant="glass" loading={loading} onClick={() => void refresh()}>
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
