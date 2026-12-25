import { useEffect, useState } from "react";
import { Button, Slider, Switch } from "glisse";
import { Card, DemoBanner, EmptyState, Notice, Row, StatusPill } from "../components/ui";
import {
  POINT_BATCH_MAX_MS,
  POINT_MARK_FADE_MS,
  POINT_RING_MAX_SECONDS,
  POINT_RING_MIN_SECONDS,
  addPointMark,
  clampRingSeconds,
  clearPointMarks,
  createPointState,
  markFadeRemainingMs,
  pointInvariants,
  pointOverlaySpec,
  tickPointMarks,
  type PointState,
} from "../lib/point";
import type { DesktopSettings } from "../lib/settings";
import { updateSettings } from "../lib/settings";
import { useI18n } from "../hooks/useI18n";

export interface PointOverlayScreenProps {
  settings: DesktopSettings;
  onUpdateSettings: (next: DesktopSettings) => void;
}

export function PointOverlayScreen({ settings, onUpdateSettings }: PointOverlayScreenProps) {
  const { t } = useI18n();
  const [point, setPoint] = useState<PointState>(() =>
    createPointState({
      enabled: settings.point.enabled,
      pointerContext: settings.point.pointerContext,
      ringSeconds: settings.point.ringSeconds,
    }),
  );
  const [clockNow, setClockNow] = useState(() => Date.now());
  const [markSeq, setMarkSeq] = useState(1);

  useEffect(() => {
    if (point.marks.length === 0) return;
    const timer = window.setInterval(() => {
      const now = Date.now();
      setClockNow(now);
      setPoint((prev) => tickPointMarks(prev, now));
    }, 250);
    return () => window.clearInterval(timer);
  }, [point.marks.length]);

  function updatePointSettings(patch: Partial<DesktopSettings["point"]>) {
    const merged = { ...settings.point, ...patch };
    merged.ringSeconds = clampRingSeconds(merged.ringSeconds);
    setPoint((prev) => {
      let next = { ...prev, enabled: merged.enabled, pointerContext: merged.pointerContext, ringSeconds: merged.ringSeconds };
      if (!merged.enabled) next = clearPointMarks(next);
      return next;
    });
    onUpdateSettings(updateSettings(settings, { point: merged }));
  }

  function placeMark() {
    const now = Date.now();
    const id = `demo-mark-${markSeq}`;
    setClockNow(now);
    setMarkSeq((seq) => seq + 1);
    setPoint((prev) => addPointMark(prev, id, t("point.mark"), now));
  }

  const invariants = pointInvariants();
  const spec = pointOverlaySpec();

  return (
    <div className="gd-grid">
      <Card
        title={t("point.title")}
        subtitle={t("point.subtitle")}
        badge={<StatusPill tone={point.enabled ? "warn" : "neutral"}>{point.enabled ? t("point.enabledDemo") : t("point.offDefault")}</StatusPill>}
        testId="point-screen"
      >
        <DemoBanner>{t("point.demoBanner")}</DemoBanner>
        <div style={{ marginTop: 12 }}>
          <Row
            label={t("point.enabled")}
            hint="Default off; only activated on explicit user request. Batch ends after 10 minutes or on forward."
          >
            <Switch
              aria-label={t("point.enabled")}
              checked={point.enabled}
              onCheckedChange={(checked) => updatePointSettings({ enabled: checked })}
            />
          </Row>
          <Row
            label={t("point.pointer")}
            hint="Pointer context skips goldendive's own ignore-mouse windows when resolving the target."
          >
            <Switch
              aria-label="Point pointer context"
              checked={point.pointerContext}
              onCheckedChange={(checked) => updatePointSettings({ pointerContext: checked })}
            />
          </Row>
          <Row
            label={t("point.ring")}
            hint={`Clamped to ${POINT_RING_MIN_SECONDS}–${POINT_RING_MAX_SECONDS}s (default 6s). Mark fade is fixed at ${POINT_MARK_FADE_MS / 1000}s.`}
          >
            <span className="gd-mono">{point.ringSeconds}s</span>
            <Slider
              aria-label="Point ring duration seconds"
              value={point.ringSeconds}
              min={POINT_RING_MIN_SECONDS}
              max={POINT_RING_MAX_SECONDS}
              step={1}
              onValueChange={(value) => updatePointSettings({ ringSeconds: value })}
              style={{ width: 140 }}
            />
          </Row>
        </div>

        <div className="gd-button-row" style={{ marginTop: 10 }}>
          <Button size="sm" variant="filled" onClick={placeMark} disabled={!point.enabled}>
            {t("point.place")}
          </Button>
          <Button size="sm" variant="glass" onClick={() => setPoint((prev) => clearPointMarks(prev))} disabled={point.marks.length === 0}>
            {t("point.clear")}
          </Button>
          <StatusPill tone="neutral">{t("point.activeMarks", { count: point.marks.length })}</StatusPill>
        </div>

        {!point.enabled ? <Notice tone="info">{t("point.offNotice")}</Notice> : null}

        <div className="gd-preview-card" style={{ marginTop: 10 }}>
          <div className="gd-field-label">{t("point.activeLabel")}</div>
          {point.marks.length === 0 ? (
            <EmptyState>{t("point.empty")}</EmptyState>
          ) : (
            <ul className="gd-list" style={{ marginTop: 6 }}>
              {point.marks.map((mark) => (
                <li key={mark.id} className="gd-list-item gd-mark-row">
                  <span>
                    {mark.label} <span className="gd-mono">{mark.id}</span>
                  </span>
                  <StatusPill tone="warn">
                    {t("point.fades", { seconds: (markFadeRemainingMs(mark, clockNow) / 1000).toFixed(1) })}
                  </StatusPill>
                </li>
              ))}
            </ul>
          )}
        </div>
      </Card>

      <Card
        title={t("point.invariantsTitle")}
        subtitle={t("point.invariantsSubtitle")}
        badge={<StatusPill tone="neutral">{t("common.specificationNotProbe")}</StatusPill>}
      >
        <div className="gd-kv-grid">
          <div className="gd-field-value">
            <div className="gd-field-label">{t("point.panelSpec")}</div>
            <div className="gd-field-content gd-mono">
              kind={spec.kind} level={spec.level} nonactivating={String(spec.nonactivating)} clickThrough=
              {String(spec.clickThrough)} keyPolicy={spec.keyPolicy}
            </div>
          </div>
          <div className="gd-field-value">
            <div className="gd-field-label">{t("point.sharingType")}</div>
            <div className="gd-field-content gd-mono">
              {t("point.sharingValue", { value: invariants.sharing === "none" ? ".none" : ".readOnly" })}
            </div>
          </div>
          <div className="gd-field-value">
            <div className="gd-field-label">{t("point.canBecomeKey")}</div>
            <div className="gd-field-content">
              {String(invariants.canBecomeKey)} — {t("point.neverFocus")}
            </div>
          </div>
          <div className="gd-field-value">
            <div className="gd-field-label">{t("point.timing")}</div>
            <div className="gd-field-content">
              {t("point.timingValue", {
                fade: invariants.markFadeMs / 1000,
                batch: POINT_BATCH_MAX_MS / 60_000,
              })}
            </div>
          </div>
        </div>
        <div className="gd-hint" style={{ marginTop: 10 }}>
          {t("point.hint")}
        </div>
        <Notice tone="info">{t("point.notice")}</Notice>
      </Card>
    </div>
  );
}
