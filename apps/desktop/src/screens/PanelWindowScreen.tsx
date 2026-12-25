import { useEffect, useState } from "react";
import { createBridge, isTauriRuntime } from "../lib/bridge";
import {
  PANEL_TITLES,
  panelEntryFor,
  panelSpecFor,
  type PanelEntry,
  type PanelId,
} from "../lib/panelWindows";
import { Notice, StatusPill } from "../components/ui";

const PANEL_BODY: Record<PanelId, { heading: string; detail: string }> = {
  hud: {
    heading: "HUD command bar window",
    detail:
      "Minimal HUD surface. Listening, run phase, input mode and 70–160% scale remain shell state; no live HUD state stream is wired yet.",
  },
  draw: {
    heading: "Draw / overlay surface",
    detail:
      "Transparent draw layer. Ink/canvas capture and hit-rects are not wired yet; the window defaults to click-through and sharingType .none (content_protected).",
  },
  point: {
    heading: "Point overlay surface",
    detail:
      "Point overlay window. Point is off by default; marks, capture batch, fade rendering and forwarding are not wired yet.",
  },
  taskboard: {
    heading: "Task board window",
    detail:
      "Task board surface. TaskStore/ClockReport rows are not wired yet; the 4-row cap and six-clock model remain shell demo state.",
  },
  output: {
    heading: "Output card window",
    detail:
      "Output card surface. No live result stream is wired yet; the 20s hover-pause timer remains shell demo state.",
  },
};

export interface PanelWindowScreenProps {
  panel: PanelId;
}

export function PanelWindowScreen({ panel }: PanelWindowScreenProps) {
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

  const body = PANEL_BODY[panel];
  const spec = panelSpecFor(panel);

  return (
    <main
      className="gd-panel-window"
      data-panel={panel}
      data-testid={`panel-window-${panel}`}
      aria-label={`${PANEL_TITLES[panel]} panel window`}
    >
      <header className="gd-panel-window-header">
        <div>
          <div className="gd-panel-window-kicker">
            goldendive panel window · <span className="gd-mono">{entry.windowLabel}</span>
          </div>
          <h1 className="gd-panel-window-title">{PANEL_TITLES[panel]}</h1>
        </div>
        <StatusPill tone={entry.visible ? "info" : entry.open ? "warn" : "neutral"}>
          {entry.visible ? "visible" : entry.open ? "open · hidden" : "closed"}
        </StatusPill>
      </header>

      <div className="gd-panel-window-status">
        <StatusPill tone="neutral">level {entry.level}</StatusPill>
        <StatusPill tone={entry.clickThrough ? "warn" : "neutral"}>
          click-through {entry.clickThrough ? "on" : "off"}
        </StatusPill>
        <StatusPill tone={entry.capabilities.focusable ? "neutral" : "ok"}>
          {entry.capabilities.focusable ? "focusable" : "never key"}
        </StatusPill>
        <StatusPill tone={entry.sharing === "none" ? "ok" : "warn"}>sharing {entry.sharing}</StatusPill>
        <StatusPill tone="neutral">route {entry.route}</StatusPill>
      </div>

      <section className="gd-panel-window-body">
        <h2>{body.heading}</h2>
        <p>{body.detail}</p>
        <p className="gd-hint">
          gd-desktop spec: <span className="gd-mono">{entry.specKind}</span> · level {spec.level} · nonactivating=
          {String(spec.nonactivating)} · keyPolicy {spec.keyPolicy} · sharing {spec.sharing} · clickThrough default{" "}
          {String(spec.clickThrough)}.
        </p>
      </section>

      <Notice tone="info">
        Real Tauri secondary WebView window (created by open_panel). Limitations: {entry.limitations.join(" ")}
      </Notice>
    </main>
  );
}
