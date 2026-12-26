import { useEffect, useState } from "react";
import { Button, Select } from "glisse";
import type { BackendSnapshot } from "../../hooks/useBackend";
import type { DesktopSettings } from "../../lib/settings";
import { panelMonitorLabel, type PanelEntry, type PanelMonitor } from "../../lib/panelWindows";
import { createBridge } from "../../lib/bridge";
import { Card, Notice, StatusPill } from "../ui";
import { useI18n } from "../../hooks/useI18n";

export interface NativePanelsPanelProps {
  backend: BackendSnapshot;
  settings: DesktopSettings;
  compact?: boolean;
}

function implementedSummary(entry: PanelEntry): string {
  const caps = entry.capabilities;
  return [
    "decorations off",
    "transparent",
    caps.skipTaskbar ? "skip taskbar" : null,
    caps.visibleOnAllWorkspaces ? "all workspaces" : null,
    caps.alwaysOnTop ? "always-on-top (floating)" : "normal level",
    caps.focusable ? "focusable (click-to-key best-effort)" : "focusable=false (never key)",
    "click-through via set_ignore_cursor_events",
    caps.sharingTypeViaContentProtected ? "sharing via content_protected" : null,
  ]
    .filter((item): item is string => Boolean(item))
    .join(" · ");
}

export function NativePanelsPanel({ backend, settings, compact = false }: NativePanelsPanelProps) {
  const { t } = useI18n();
  const panels = backend.panels;
  const canControl = backend.source === "tauri" && panels.supported;
  const pointEnabled = settings.point.enabled;
  const [monitors, setMonitors] = useState<PanelMonitor[]>([]);
  const [monitorError, setMonitorError] = useState<string | null>(null);
  const [selectedMonitor, setSelectedMonitor] = useState<number | undefined>(undefined);

  useEffect(() => {
    if (backend.source !== "tauri") return;
    let cancelled = false;
    void createBridge().getPanelMonitors().then((result) => {
      if (cancelled || result.source !== "tauri") return;
      setMonitors(result.data);
      setMonitorError(result.error ?? null);
      if (
        selectedMonitor !== undefined &&
        !result.data.some((monitor) => monitor.index === selectedMonitor)
      ) {
        setSelectedMonitor(undefined);
      }
    });
    return () => {
      cancelled = true;
    };
  }, [backend.source, selectedMonitor]);
  return (
    <Card
      title={t("native.title")}
      subtitle={t("native.subtitle")}
      badge={
        <StatusPill tone={canControl ? "info" : "warn"}>
          {canControl
            ? t("native.badge", { visible: panels.visibleCount, open: panels.openCount })
            : t("native.required")}
        </StatusPill>
      }
      testId="native-panels-panel"
      className={compact ? undefined : "gd-grid-wide"}
    >
      {!canControl ? (
        <Notice tone="warn">
          {backend.source === "mock" ? t("native.mockNotice") : panels.detail}
        </Notice>
      ) : (
        <Notice tone="info">{t("native.liveNotice")}</Notice>
      )}
      {backend.panelError ? <Notice tone="warn">{backend.panelError}</Notice> : null}
      {monitorError ? <Notice tone="warn">{monitorError}</Notice> : null}
      {canControl ? (
        <div className="gd-toolbar-row" style={{ marginTop: 10, alignItems: "center", gap: 10 }}>
          <Select
            aria-label={t("native.monitorAria")}
            value={selectedMonitor === undefined ? "auto" : String(selectedMonitor)}
            items={[
              { value: "auto", label: t("native.monitorAuto") },
              ...monitors.map((monitor) => ({
                value: String(monitor.index),
                label: panelMonitorLabel(monitor),
              })),
            ]}
            onValueChange={(value) => {
              if (value === "auto") {
                setSelectedMonitor(undefined);
                return;
              }
              const index = Number(value);
              if (Number.isInteger(index) && monitors.some((monitor) => monitor.index === index)) {
                setSelectedMonitor(index);
              }
            }}
          />
          <StatusPill tone="neutral">{t("native.monitorCount", { count: monitors.length })}</StatusPill>
        </div>
      ) : null}
      {canControl ? <div className="gd-hint">{t("native.monitorHint")}</div> : null}
      <div className="gd-button-row" style={{ marginTop: 10 }}>
        <Button
          size="sm"
          variant="glass"
          disabled={!canControl || panels.visibleCount === 0}
          onClick={() => void backend.hidePanels()}
        >
          {t("native.hideAll")}
        </Button>
        <StatusPill tone={panels.simulated ? "warn" : "neutral"}>
          {panels.simulated
            ? t("native.mockSnapshot")
            : canControl
              ? t("native.shellTracked")
              : t("native.unavailable")}
        </StatusPill>
        <StatusPill tone="neutral">liveProbe=false</StatusPill>
      </div>

      <div className="gd-stack" style={{ marginTop: 12 }}>
        {panels.panels.map((entry) => {
          const pointBlocked = entry.kind === "point" && !pointEnabled;
          const openDisabled = !canControl || pointBlocked;
          return (
            <div
              key={entry.kind}
              className="gd-preview-card"
              data-testid={`panel-row-${entry.kind}`}
              data-open={entry.open ? "true" : "false"}
            >
              <div className="gd-task-row-top">
                <div style={{ minWidth: 0 }}>
                  <div className="gd-task-title">
                    {entry.title} <span className="gd-mono">{entry.kind}</span>
                  </div>
                  <div className="gd-task-meta">
                    {t("native.specMeta", {
                      spec: entry.specKind,
                      level: entry.level,
                      key: entry.keyPolicy,
                      sharing: entry.sharing,
                      route: entry.route,
                    })}
                  </div>
                </div>
                <StatusPill tone={entry.visible ? "info" : entry.open ? "warn" : "neutral"}>
                  {entry.visible ? t("panel.visible") : entry.open ? t("panel.openHidden") : t("panel.closed")}
                </StatusPill>
              </div>

              <div className="gd-button-row" style={{ marginTop: 9 }}>
                <Button
                  size="sm"
                  variant="filled"
                  disabled={openDisabled}
                  onClick={() => void backend.openPanel(entry.kind, selectedMonitor)}
                >
                  {entry.open ? t("common.show") : t("common.open")}
                </Button>
                <Button
                  size="sm"
                  variant="glass"
                  disabled={!canControl || !entry.open}
                  onClick={() => void backend.closePanel(entry.kind)}
                >
                  {t("common.close")}
                </Button>
                <Button
                  size="sm"
                  variant={entry.clickThrough ? "glass" : "filled"}
                  aria-pressed={entry.clickThrough}
                  disabled={!canControl || !entry.open}
                  onClick={() => void backend.setPanelClickThrough(entry.kind, !entry.clickThrough)}
                >
                  {t("native.clickThrough", {
                    state: entry.clickThrough ? t("panel.on") : t("panel.off"),
                  })}
                </Button>
                <StatusPill tone={entry.clickThrough ? "warn" : "neutral"}>
                  {t("native.defaultClick", {
                    state: entry.defaultClickThrough ? t("panel.on") : t("panel.off"),
                  })}
                </StatusPill>
                <StatusPill tone={entry.contentProtected ? "ok" : "warn"}>
                  {entry.contentProtected ? t("native.private") : t("native.readOnly")}
                </StatusPill>
                <StatusPill tone={entry.capabilities.levelExact ? "ok" : "warn"}>
                  {entry.capabilities.levelExact ? t("native.levelExact") : t("native.levelApprox")}
                </StatusPill>
              </div>

              {!compact ? (
                <div className="gd-hint" style={{ marginTop: 8 }}>
                  <strong>{t("native.implemented")}</strong> {implementedSummary(entry)}.
                  <br />
                  <strong>{t("native.limited")}</strong> {entry.limitations.join(" ")}
                </div>
              ) : (
                <div className="gd-hint" style={{ marginTop: 8 }}>
                  <strong>{t("native.implemented")}</strong> {implementedSummary(entry)}.
                  <br />
                  <strong>{t("native.limited")}</strong> NSPanel nonactivating (limited) · screenSaver level
                  (exact={String(entry.capabilities.levelExact)}; macOS native NSWindow layer, probe via panel_native_probe) ·
                  CGEventTap not wired · sharing/collection applied natively on macOS (in-process readback, no CGWindowList).
                </div>
              )}

              {pointBlocked ? (
                <div className="gd-hint" style={{ marginTop: 6 }}>
                  {t("native.pointOff")}
                </div>
              ) : null}
            </div>
          );
        })}
      </div>
    </Card>
  );
}
