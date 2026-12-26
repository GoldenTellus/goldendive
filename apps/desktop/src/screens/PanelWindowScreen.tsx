import { useEffect, useState } from "react";
import { createBridge, isTauriRuntime } from "../lib/bridge";
import {
  panelEntryFor,
  panelSpecFor,
  type PanelEntry,
  type PanelId,
} from "../lib/panelWindows";
import { Notice, StatusPill } from "../components/ui";
import { useI18n } from "../hooks/useI18n";
import { PanelLiveBody } from "../components/panels/PanelLiveBody";
import type { MessageKey } from "../lib/i18n";

const PANEL_BODY_KEYS: Record<PanelId, { heading: MessageKey; detail: MessageKey }> = {
  hud: { heading: "panel.heading.hud", detail: "panel.detail.hud" },
  draw: { heading: "panel.heading.draw", detail: "panel.detail.draw" },
  point: { heading: "panel.heading.point", detail: "panel.detail.point" },
  taskboard: { heading: "panel.heading.taskboard", detail: "panel.detail.taskboard" },
  output: { heading: "panel.heading.output", detail: "panel.detail.output" },
};

export interface PanelWindowScreenProps {
  panel: PanelId;
}

export function PanelWindowScreen({ panel }: PanelWindowScreenProps) {
  const { t } = useI18n();
  const [entry, setEntry] = useState<PanelEntry>(() =>
    panelEntryFor(panel, { open: true, visible: true }),
  );

  useEffect(() => {
    if (!isTauriRuntime()) return;
    const bridge = createBridge();
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void bridge.getPanelState().then((result) => {
      if (cancelled || result.source !== "tauri" || !result.data.supported) return;
      const next = result.data.panels.find((item) => item.kind === panel);
      if (next) setEntry(next);
    });
    void bridge
      .subscribePanelState((snapshot) => {
        if (cancelled) return;
        const next = snapshot.panels.find((item) => item.kind === panel);
        if (next) setEntry(next);
      })
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [panel]);

  const body = PANEL_BODY_KEYS[panel];
  const spec = panelSpecFor(panel);
  const title = t(`panel.title.${panel}` as MessageKey);

  return (
    <main
      className="gd-panel-window"
      data-panel={panel}
      data-testid={`panel-window-${panel}`}
      aria-label={t("panel.windowAria", { title })}
    >
      <header className="gd-panel-window-header">
        <div>
          <div className="gd-panel-window-kicker">
            {t("panel.kicker")} · <span className="gd-mono">{entry.windowLabel}</span>
          </div>
          <h1 className="gd-panel-window-title">{title}</h1>
        </div>
        <StatusPill tone={entry.visible ? "info" : entry.open ? "warn" : "neutral"}>
          {entry.visible ? t("panel.visible") : entry.open ? t("panel.openHidden") : t("panel.closed")}
        </StatusPill>
      </header>

      <div className="gd-panel-window-status">
        <StatusPill tone="neutral">{t("panel.level", { level: entry.level })}</StatusPill>
        <StatusPill tone={entry.clickThrough ? "warn" : "neutral"}>
          {t("panel.clickThrough", { state: entry.clickThrough ? t("panel.on") : t("panel.off") })}
        </StatusPill>
        <StatusPill tone={entry.capabilities.focusable ? "neutral" : "ok"}>
          {entry.capabilities.focusable ? t("panel.focusable") : t("panel.neverKey")}
        </StatusPill>
        <StatusPill tone={entry.sharing === "none" ? "ok" : "warn"}>
          {t("panel.sharing", { sharing: entry.sharing })}
        </StatusPill>
        <StatusPill tone="neutral">{t("panel.route", { route: entry.route })}</StatusPill>
      </div>

      <section className="gd-panel-window-body">
        <h2>{t(body.heading)}</h2>
        {panel === "hud" || panel === "taskboard" || panel === "output" ? (
          <PanelLiveBody panel={panel} />
        ) : (
          <p>{t(body.detail)}</p>
        )}
        <p className="gd-hint">
          {t("panel.specLine", {
            kind: entry.specKind,
            level: spec.level,
            nonactivating: String(spec.nonactivating),
            keyPolicy: spec.keyPolicy,
            sharing: spec.sharing,
            clickThrough: String(spec.clickThrough),
          })}
        </p>
      </section>

      <Notice tone="info">
        {t("panel.limitations", { limitations: entry.limitations.join(" ") })}
      </Notice>
    </main>
  );
}
