import { useState } from "react";
import { SegmentedControl, Switch } from "glisse";
import { Card, Notice, Row, StatusPill } from "../ui";
import {
  PANEL_SPECS,
  WINDOW_KINDS,
  createOverlayState,
  effectiveSharing,
  overlayFlags,
  selectCaptureMode,
  setModelVisibleToggle,
  setOverlayPhase,
  setPrivateWindow,
  sharingProbeInfo,
  type CaptureMode,
  type OverlayPhase,
  type OverlayState,
} from "../../lib/panels";
import type { PanelSpecDto } from "../../lib/bridge";
import type { DesktopSettings } from "../../lib/settings";
import { updateSettings } from "../../lib/settings";

const CAPTURE_ITEMS = [
  { value: "none", label: "None" },
  { value: "screen", label: "Screen capture" },
  { value: "window", label: "Window capture" },
];

const PHASE_ITEMS = [
  { value: "hidden", label: "Hidden" },
  { value: "passive", label: "Passive" },
  { value: "confirmPill", label: "Confirm pill" },
  { value: "drawing", label: "Drawing" },
  { value: "pointing", label: "Pointing" },
];

const KIND_LABELS: Record<(typeof WINDOW_KINDS)[number], string> = {
  overlay: "overlay",
  draw: "draw",
  confirm: "confirm",
  island: "island",
  hud: "hud",
  output: "output",
  point: "point",
  permissionHelper: "permission-helper",
  dashboard: "dashboard",
  settings: "settings",
};

export interface SharingPanelProps {
  settings: DesktopSettings;
  onChange: (next: DesktopSettings) => void;
  backendSpecs: PanelSpecDto[];
  specsSource: string;
}

export function SharingPanel({ settings, onChange, backendSpecs, specsSource }: SharingPanelProps) {
  const [overlay, setOverlay] = useState<OverlayState>(() =>
    createOverlayState({
      captureMode: settings.captureMode,
      privateWindow: settings.privateWindow,
      modelVisibleToggle: settings.modelVisibleToggle,
    }),
  );

  function apply(next: OverlayState) {
    setOverlay(next);
    onChange(
      updateSettings(settings, {
        captureMode: next.captureMode,
        privateWindow: next.privateWindow,
        modelVisibleToggle: next.modelVisibleToggle,
      }),
    );
  }

  const flags = overlayFlags(overlay);
  const byKind = new Map(backendSpecs.map((spec) => [spec.kind, spec]));
  const sourceLabel = backendSpecs.length === WINDOW_KINDS.length ? specsSource : "frontend mirror (mock fallback)";

  return (
    <Card
      title="Overlay, sharingType & model visibility"
      subtitle="Explicit panel state model; private windows never include the draw layer"
      badge={<StatusPill tone={overlay.modelCanSeeDraw ? "warn" : "neutral"}>{overlay.modelCanSeeDraw ? "draw visible to model" : "draw hidden"}</StatusPill>}
      testId="sharing-panel"
      className="gd-grid-wide"
    >
      <Row
        label="Capture mode"
        hint="Model-visible draw layer requires screen capture (not window capture) and a non-private target."
      >
        <SegmentedControl
          aria-label="Capture mode"
          value={overlay.captureMode}
          onValueChange={(value) => apply(selectCaptureMode(overlay, value as CaptureMode))}
          items={CAPTURE_ITEMS}
        />
      </Row>
      <Row
        label="Private window"
        hint="Private frames never include the draw layer; draw sharingType is forced to .none and the window list is re-sent."
      >
        <Switch
          aria-label="Private window"
          checked={overlay.privateWindow}
          onCheckedChange={(checked) => apply(setPrivateWindow(overlay, checked))}
        />
      </Row>
      <Row
        label="Let model see overlay / draw layer"
        hint="Default off. Only screen capture && !private && this toggle → draw layer enters frames with sharingType=.readOnly."
      >
        <Switch
          aria-label="Let model see overlay draw layer"
          checked={overlay.modelVisibleToggle}
          onCheckedChange={(checked) => apply(setModelVisibleToggle(overlay, checked))}
        />
      </Row>
      <Row label="Overlay phase" hint="Only the confirm pill can become key and take mouse events; all other phases are click-through.">
        <SegmentedControl
          aria-label="Overlay phase"
          value={overlay.phase}
          onValueChange={(value) => setOverlay(setOverlayPhase(overlay, value as OverlayPhase))}
          items={PHASE_ITEMS}
        />
      </Row>

      <div className="gd-kv-grid" style={{ marginBottom: 10 }}>
        <div className="gd-field-value" data-testid="model-can-see-draw">
          <div className="gd-field-label">modelCanSeeDraw</div>
          <div className="gd-field-content">{String(overlay.modelCanSeeDraw)}</div>
        </div>
        <div className="gd-field-value" data-testid="draw-sharing">
          <div className="gd-field-label">draw sharingType</div>
          <div className="gd-field-content gd-mono">{overlay.drawSharing === "none" ? ".none" : ".readOnly"}</div>
        </div>
        <div className="gd-field-value">
          <div className="gd-field-label">Overlay flags</div>
          <div className="gd-field-content gd-mono">
            nonactivating={String(flags.nonactivating)} clickThrough={String(flags.clickThrough)} canBecomeKey=
            {String(flags.canBecomeKey)} hit={flags.hitTest} sharing={flags.sharing === "none" ? ".none" : ".readOnly"}
          </div>
        </div>
        <div className="gd-field-value">
          <div className="gd-field-label">Window list resend</div>
          <div className="gd-field-content">{overlay.resendWindowList ? "required after change" : "not required"}</div>
        </div>
      </div>

      {overlay.resendWindowList ? (
        <Notice tone="warn">
          Draw sharingType changed. ADR-0001 requires notifying screen capture and resending the window list; Rust
          window/sharing commands are not wired in this shell, so only the state transition is recorded.
        </Notice>
      ) : null}
      <Notice tone="info">
        HUD/output sharingType remains PoC-pending; the conservative spec uses .readOnly (never .none without an explicit
        decision). Overlay/draw/island/confirm/point/permission-helper are explicitly .none — runtime probe still pending.
      </Notice>

      <div className="gd-table-wrap" style={{ marginTop: 12 }}>
        <table className="gd-table" aria-label="Panel specifications">
          <thead>
            <tr>
              <th>Window</th>
              <th>Level</th>
              <th>Nonactivating</th>
              <th>Key policy</th>
              <th>sharingType</th>
              <th>Probe label</th>
            </tr>
          </thead>
          <tbody>
            {WINDOW_KINDS.map((kind) => {
              const dto = byKind.get(kind);
              const spec = dto ?? PANEL_SPECS[kind];
              const probe = sharingProbeInfo(kind);
              const sharing = effectiveSharing(kind, overlay);
              return (
                <tr key={kind}>
                  <td>
                    <span className="gd-mono">{KIND_LABELS[kind]}</span>
                  </td>
                  <td>{spec.level}</td>
                  <td>{spec.nonactivating ? "yes" : "no"}</td>
                  <td>{spec.keyPolicy}</td>
                  <td>
                    <span className="gd-mono">{sharing === "none" ? ".none" : ".readOnly"}</span>
                  </td>
                  <td>
                    <StatusPill tone={kind === "draw" && overlay.drawSharing === "readOnly" ? "warn" : "neutral"}>
                      {kind === "draw" ? (overlay.drawSharing === "readOnly" ? "model-visible opt-in" : "explicit-none") : probe.label}
                    </StatusPill>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      <div className="gd-hint" style={{ marginTop: 8 }}>
        Panel spec source: {sourceLabel} (live probe: no — all rows are specification/mock values, not runtime OS probes).
      </div>
    </Card>
  );
}
