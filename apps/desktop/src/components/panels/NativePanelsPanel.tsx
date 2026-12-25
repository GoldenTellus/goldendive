import { Button } from "glisse";
import type { BackendSnapshot } from "../../hooks/useBackend";
import type { DesktopSettings } from "../../lib/settings";
import type { PanelEntry } from "../../lib/panelWindows";
import { Card, Notice, StatusPill } from "../ui";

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
  const panels = backend.panels;
  const canControl = backend.source === "tauri" && panels.supported;
  const pointEnabled = settings.point.enabled;
  return (
    <Card
      title="Native panel windows"
      subtitle="Real Tauri secondary WebView windows for HUD, Draw/Overlay, Point, Task board and Output card"
      badge={
        <StatusPill tone={canControl ? "info" : "warn"}>
          {canControl ? `${panels.visibleCount} visible · ${panels.openCount} open` : "Tauri runtime required"}
        </StatusPill>
      }
      testId="native-panels-panel"
      className={compact ? undefined : "gd-grid-wide"}
    >
      {!canControl ? (
        <Notice tone="warn">
          {backend.source === "mock"
            ? "Web preview: Tauri window commands are unavailable; panel controls are disabled and no OS window is created."
            : panels.detail}
        </Notice>
      ) : (
        <Notice tone="info">
          Real windows via Tauri WebviewWindowBuilder with safe defaults from gd-desktop::spec_for. No runtime
          CGWindowList probe is run; window state is tracked by the shell.
        </Notice>
      )}
      {backend.panelError ? <Notice tone="warn">{backend.panelError}</Notice> : null}
      <div className="gd-button-row" style={{ marginTop: 10 }}>
        <Button
          size="sm"
          variant="glass"
          disabled={!canControl || panels.visibleCount === 0}
          onClick={() => void backend.hidePanels()}
        >
          Hide all panels
        </Button>
        <StatusPill tone={panels.simulated ? "warn" : "neutral"}>
          {panels.simulated ? "mock snapshot" : canControl ? "shell-tracked window state" : "unavailable"}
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
                    spec {entry.specKind} · level {entry.level} · key {entry.keyPolicy} · sharing {entry.sharing} · route{" "}
                    <span className="gd-mono">{entry.route}</span>
                  </div>
                </div>
                <StatusPill tone={entry.visible ? "info" : entry.open ? "warn" : "neutral"}>
                  {entry.visible ? "visible" : entry.open ? "open · hidden" : "closed"}
                </StatusPill>
              </div>

              <div className="gd-button-row" style={{ marginTop: 9 }}>
                <Button
                  size="sm"
                  variant="filled"
                  disabled={openDisabled}
                  onClick={() => void backend.openPanel(entry.kind)}
                >
                  {entry.open ? "Show" : "Open"}
                </Button>
                <Button
                  size="sm"
                  variant="glass"
                  disabled={!canControl || !entry.open}
                  onClick={() => void backend.closePanel(entry.kind)}
                >
                  Close
                </Button>
                <Button
                  size="sm"
                  variant={entry.clickThrough ? "glass" : "filled"}
                  aria-pressed={entry.clickThrough}
                  disabled={!canControl || !entry.open}
                  onClick={() => void backend.setPanelClickThrough(entry.kind, !entry.clickThrough)}
                >
                  Click-through: {entry.clickThrough ? "on" : "off"}
                </Button>
                <StatusPill tone={entry.clickThrough ? "warn" : "neutral"}>
                  default click-through {entry.defaultClickThrough ? "on" : "off"}
                </StatusPill>
                <StatusPill tone={entry.contentProtected ? "ok" : "warn"}>
                  {entry.contentProtected ? "private (.none)" : "readOnly"}
                </StatusPill>
                <StatusPill tone={entry.capabilities.levelExact ? "ok" : "warn"}>
                  level {entry.capabilities.levelExact ? "exact" : "approximated"}
                </StatusPill>
              </div>

              {!compact ? (
                <div className="gd-hint" style={{ marginTop: 8 }}>
                  <strong>Implemented:</strong> {implementedSummary(entry)}.
                  <br />
                  <strong>Limited / unsupported:</strong> {entry.limitations.join(" ")}
                </div>
              ) : (
                <div className="gd-hint" style={{ marginTop: 8 }}>
                  <strong>Implemented:</strong> {implementedSummary(entry)}.
                  <br />
                  <strong>Limited / unsupported:</strong> NSPanel nonactivating (limited) · screenSaver level
                  (limited/unsupported; exact={String(entry.capabilities.levelExact)}) · NSVisualEffectView not wired ·
                  CGEventTap not wired · sharing via content_protected (no runtime probe).
                </div>
              )}

              {pointBlocked ? (
                <div className="gd-hint" style={{ marginTop: 6 }}>
                  Point is off by default. Enable it in Settings → Point overlay to open this panel.
                </div>
              ) : null}
            </div>
          );
        })}
      </div>
    </Card>
  );
}
