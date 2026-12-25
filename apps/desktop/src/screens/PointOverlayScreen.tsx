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

export interface PointOverlayScreenProps {
  settings: DesktopSettings;
  onUpdateSettings: (next: DesktopSettings) => void;
}

export function PointOverlayScreen({ settings, onUpdateSettings }: PointOverlayScreenProps) {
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
    setPoint((prev) => addPointMark(prev, id, "Demo mark", now));
  }

  const invariants = pointInvariants();
  const spec = pointOverlaySpec();

  return (
    <div className="gd-grid">
      <Card
        title="Point overlay controls"
        subtitle="User-request-only pointer marks; 3s fade; screenSaver nonactivating click-through panel"
        badge={<StatusPill tone={point.enabled ? "warn" : "neutral"}>{point.enabled ? "enabled (demo)" : "off by default"}</StatusPill>}
        testId="point-screen"
      >
        <DemoBanner>
          Marks below are simulated. The native Point panel window (only opened on explicit request; Point is off by
          default) is a minimal transparent Tauri WebView window; capture/forward wiring is pending.
        </DemoBanner>
        <div style={{ marginTop: 12 }}>
          <Row
            label="Point overlay enabled"
            hint="Default off; only activated on explicit user request. Batch ends after 10 minutes or on forward."
          >
            <Switch
              aria-label="Point overlay enabled"
              checked={point.enabled}
              onCheckedChange={(checked) => updatePointSettings({ enabled: checked })}
            />
          </Row>
          <Row
            label="Pointer context"
            hint="Pointer context skips goldendive's own ignore-mouse windows when resolving the target."
          >
            <Switch
              aria-label="Point pointer context"
              checked={point.pointerContext}
              onCheckedChange={(checked) => updatePointSettings({ pointerContext: checked })}
            />
          </Row>
          <Row
            label="Ring display duration"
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
            Place demo mark
          </Button>
          <Button size="sm" variant="glass" onClick={() => setPoint((prev) => clearPointMarks(prev))} disabled={point.marks.length === 0}>
            Clear marks
          </Button>
          <StatusPill tone="neutral">{point.marks.length} active marks</StatusPill>
        </div>

        {!point.enabled ? (
          <Notice tone="info">Point is off. Enable it to simulate a mark; in the real app marks require an explicit user request.</Notice>
        ) : null}

        <div className="gd-preview-card" style={{ marginTop: 10 }}>
          <div className="gd-field-label">Active marks (fade after 3s)</div>
          {point.marks.length === 0 ? (
            <EmptyState>No active marks. Place a demo mark to see the 3s fade.</EmptyState>
          ) : (
            <ul className="gd-list" style={{ marginTop: 6 }}>
              {point.marks.map((mark) => (
                <li key={mark.id} className="gd-list-item gd-mark-row">
                  <span>
                    {mark.label} <span className="gd-mono">{mark.id}</span>
                  </span>
                  <StatusPill tone="warn">fades in {(markFadeRemainingMs(mark, clockNow) / 1000).toFixed(1)}s</StatusPill>
                </li>
              ))}
            </ul>
          )}
        </div>
      </Card>

      <Card
        title="Point panel invariants"
        subtitle="Explicit state from gd-desktop / ADR-0001; runtime probe is pending"
        badge={<StatusPill tone="neutral">specification, not probe</StatusPill>}
      >
        <div className="gd-kv-grid">
          <div className="gd-field-value">
            <div className="gd-field-label">Panel spec</div>
            <div className="gd-field-content gd-mono">
              kind={spec.kind} level={spec.level} nonactivating={String(spec.nonactivating)} clickThrough=
              {String(spec.clickThrough)} keyPolicy={spec.keyPolicy}
            </div>
          </div>
          <div className="gd-field-value">
            <div className="gd-field-label">sharingType</div>
            <div className="gd-field-content gd-mono">
              {invariants.sharing === "none" ? ".none" : ".readOnly"} (explicit; live probe pending)
            </div>
          </div>
          <div className="gd-field-value">
            <div className="gd-field-label">Can become key</div>
            <div className="gd-field-content">{String(invariants.canBecomeKey)} — never steals focus</div>
          </div>
          <div className="gd-field-value">
            <div className="gd-field-label">Timing</div>
            <div className="gd-field-content">
              mark fade {invariants.markFadeMs / 1000}s · batch max {POINT_BATCH_MAX_MS / 60_000}min
            </div>
          </div>
        </div>
        <div className="gd-hint" style={{ marginTop: 10 }}>
          Per-screen screenSaver level panels, nonactivating, fully click-through, never key. Marks fade after 3s. Pointer
          context skips own ignore-mouse windows. Default off and only triggered by explicit user request; batch ends after
          10 minutes or on forward.
        </div>
        <Notice tone="info">
          Simulated marks are purely local UI state. Real Point capture, overlay windows and forwarding are not wired in
          this shell.
        </Notice>
      </Card>
    </div>
  );
}
