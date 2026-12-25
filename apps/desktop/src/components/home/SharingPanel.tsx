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
import { useI18n } from "../../hooks/useI18n";
import type { MessageKey } from "../../lib/i18n";

const CAPTURE_ITEM_KEYS: Array<{ value: CaptureMode; labelKey: MessageKey }> = [
  { value: "none", labelKey: "common.none" },
  { value: "screen", labelKey: "sharing.captureScreen" },
  { value: "window", labelKey: "sharing.captureWindow" },
];

const PHASE_ITEM_KEYS: Array<{ value: OverlayPhase; labelKey: MessageKey }> = [
  { value: "hidden", labelKey: "sharing.phase.hidden" },
  { value: "passive", labelKey: "sharing.phase.passive" },
  { value: "confirmPill", labelKey: "sharing.phase.confirmPill" },
  { value: "drawing", labelKey: "sharing.phase.drawing" },
  { value: "pointing", labelKey: "sharing.phase.pointing" },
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
  const { t } = useI18n();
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
  const sourceLabel = backendSpecs.length === WINDOW_KINDS.length ? specsSource : t("home.sourceMockFallback");

  return (
    <Card
      title={t("sharing.title")}
      subtitle={t("sharing.subtitle")}
      badge={<StatusPill tone={overlay.modelCanSeeDraw ? "warn" : "neutral"}>{overlay.modelCanSeeDraw ? t("sharing.drawVisible") : t("sharing.drawHidden")}</StatusPill>}
      testId="sharing-panel"
      className="gd-grid-wide"
    >
      <Row
        label={t("sharing.capture")}
        hint="Model-visible draw layer requires screen capture (not window capture) and a non-private target."
      >
        <SegmentedControl
          aria-label={t("sharing.capture")}
          value={overlay.captureMode}
          onValueChange={(value) => apply(selectCaptureMode(overlay, value as CaptureMode))}
          items={CAPTURE_ITEM_KEYS.map((item) => ({ value: item.value, label: t(item.labelKey) }))}
        />
      </Row>
      <Row
        label={t("sharing.private")}
        hint="Private frames never include the draw layer; draw sharingType is forced to .none and the window list is re-sent."
      >
        <Switch
          aria-label={t("sharing.private")}
          checked={overlay.privateWindow}
          onCheckedChange={(checked) => apply(setPrivateWindow(overlay, checked))}
        />
      </Row>
      <Row
        label={t("sharing.modelSee")}
        hint="Default off. Only screen capture && !private && this toggle → draw layer enters frames with sharingType=.readOnly."
      >
        <Switch
          aria-label="Let model see overlay draw layer"
          checked={overlay.modelVisibleToggle}
          onCheckedChange={(checked) => apply(setModelVisibleToggle(overlay, checked))}
        />
      </Row>
      <Row label={t("sharing.phase")} hint="Only the confirm pill can become key and take mouse events; all other phases are click-through.">
        <SegmentedControl
          aria-label={t("sharing.phase")}
          value={overlay.phase}
          onValueChange={(value) => setOverlay(setOverlayPhase(overlay, value as OverlayPhase))}
          items={PHASE_ITEM_KEYS.map((item) => ({ value: item.value, label: t(item.labelKey) }))}
        />
      </Row>

      <div className="gd-kv-grid" style={{ marginBottom: 10 }}>
        <div className="gd-field-value" data-testid="model-can-see-draw">
          <div className="gd-field-label">modelCanSeeDraw</div>
          <div className="gd-field-content">{String(overlay.modelCanSeeDraw)}</div>
        </div>
        <div className="gd-field-value" data-testid="draw-sharing">
          <div className="gd-field-label">{t("sharing.drawSharing")}</div>
          <div className="gd-field-content gd-mono">{overlay.drawSharing === "none" ? ".none" : ".readOnly"}</div>
        </div>
        <div className="gd-field-value">
          <div className="gd-field-label">{t("sharing.flags")}</div>
          <div className="gd-field-content gd-mono">
            nonactivating={String(flags.nonactivating)} clickThrough={String(flags.clickThrough)} canBecomeKey=
            {String(flags.canBecomeKey)} hit={flags.hitTest} sharing={flags.sharing === "none" ? ".none" : ".readOnly"}
          </div>
        </div>
        <div className="gd-field-value">
          <div className="gd-field-label">{t("sharing.resend")}</div>
          <div className="gd-field-content">
            {overlay.resendWindowList ? t("sharing.resendRequired") : t("sharing.resendNotRequired")}
          </div>
        </div>
      </div>

      {overlay.resendWindowList ? <Notice tone="warn">{t("sharing.resendNotice")}</Notice> : null}
      <Notice tone="info">{t("sharing.notice")}</Notice>

      <div className="gd-table-wrap" style={{ marginTop: 12 }}>
        <table className="gd-table" aria-label={t("sharing.tableAria")}>
          <thead>
            <tr>
              <th>{t("sharing.col.window")}</th>
              <th>{t("sharing.col.level")}</th>
              <th>{t("sharing.col.nonactivating")}</th>
              <th>{t("sharing.col.keyPolicy")}</th>
              <th>sharingType</th>
              <th>{t("sharing.col.probe")}</th>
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
                      {kind === "draw" ? (overlay.drawSharing === "readOnly" ? t("sharing.optIn") : t("sharing.explicitNone")) : probe.label}
                    </StatusPill>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      <div className="gd-hint" style={{ marginTop: 8 }}>
        {t("sharing.source", { source: sourceLabel })}
      </div>
    </Card>
  );
}
