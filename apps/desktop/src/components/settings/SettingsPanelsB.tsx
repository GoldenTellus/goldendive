import { Button, Slider, Switch } from "glisse";
import { Notice, Row, StatusPill } from "../ui";
import type { SettingsPanelProps } from "./types";
import { RecipientList } from "../onboarding/RecipientList";
import { RefreshIcon } from "../icons";
import { updateSettings } from "../../lib/settings";
import {
  OUTPUT_CARD_DEFAULT_SECONDS,
  OUTPUT_CARD_MAX_SECONDS,
  OUTPUT_CARD_MIN_SECONDS,
} from "../../lib/outputCard";
import {
  POINT_BATCH_MAX_MS,
  POINT_MARK_FADE_MS,
  POINT_RING_MAX_SECONDS,
  POINT_RING_MIN_SECONDS,
  clampRingSeconds,
} from "../../lib/point";
import { REQUIRED_PERMISSION_ORDER, helperPillTone, relayPillTone } from "../../lib/bridge";
import { NativePanelsPanel } from "../panels/NativePanelsPanel";
import { useI18n } from "../../hooks/useI18n";

export function PointPanel({ settings, onChange, onNavigate }: SettingsPanelProps) {
  const { t } = useI18n();
  const point = settings.point;
  const update = (patch: Partial<typeof point>) =>
    onChange(updateSettings(settings, { point: { ...point, ...patch } }));
  return (
    <div className="gd-stack">
      <Row label={t("settings.point.enabled")} hint="Default off; only triggered on explicit user request; batch ends after 10 minutes or on forward.">
        <Switch
          aria-label={t("settings.point.enabled")}
          checked={point.enabled}
          onCheckedChange={(checked) => update({ enabled: checked })}
        />
      </Row>
      <Row label={t("settings.point.pointer")} hint="Skips goldendive's own ignore-mouse windows when resolving the pointer target.">
        <Switch
          aria-label="Point pointer context"
          checked={point.pointerContext}
          onCheckedChange={(checked) => update({ pointerContext: checked })}
        />
      </Row>
      <Row label={t("settings.point.ring")} hint={`Clamped ${POINT_RING_MIN_SECONDS}–${POINT_RING_MAX_SECONDS}s; default 6s. Mark fade is fixed at ${POINT_MARK_FADE_MS / 1000}s.`}>
        <span className="gd-mono">{clampRingSeconds(point.ringSeconds)}s</span>
        <Slider
          aria-label="Point ring duration seconds"
          value={clampRingSeconds(point.ringSeconds)}
          min={POINT_RING_MIN_SECONDS}
          max={POINT_RING_MAX_SECONDS}
          step={1}
          onValueChange={(value) => update({ ringSeconds: value })}
          style={{ width: 140 }}
        />
      </Row>
      <Notice tone="info">
        {t("settings.point.notice", { minutes: POINT_BATCH_MAX_MS / 60_000 })}{" "}
        <Button size="sm" variant="glass" onClick={() => onNavigate("point")}>
          {t("settings.point.open")}
        </Button>
      </Notice>
    </div>
  );
}

export function ModelOutputPanel({ settings, onChange, onboarding, backend, onNavigate }: SettingsPanelProps) {
  const { t } = useI18n();
  return (
    <div className="gd-stack">
      <Row
        label={t("settings.model.outputTimeout")}
        hint={`Default ${OUTPUT_CARD_DEFAULT_SECONDS}s, clamped ${OUTPUT_CARD_MIN_SECONDS}–${OUTPUT_CARD_MAX_SECONDS}s. Hover pauses; leaving resets from full.`}
      >
        <span className="gd-mono">{settings.outputSeconds}s</span>
        <Slider
          aria-label="Output card timeout seconds"
          value={settings.outputSeconds}
          min={OUTPUT_CARD_MIN_SECONDS}
          max={OUTPUT_CARD_MAX_SECONDS}
          step={1}
          onValueChange={(value) => onChange(updateSettings(settings, { outputSeconds: value }))}
          style={{ width: 140 }}
        />
      </Row>
      <Row label={t("settings.model.helperHealth")} hint={backend.helper.detail}>
        <StatusPill tone={helperPillTone(backend.helper.state)}>{backend.helper.state}</StatusPill>
        {backend.helper.code !== "ok" && backend.helper.code !== "mock" ? (
          <StatusPill tone="neutral">{backend.helper.code}</StatusPill>
        ) : null}
        {backend.helper.simulated ? (
          <StatusPill tone="neutral">{t("common.stubMock")}</StatusPill>
        ) : backend.helper.liveProbe ? (
          <StatusPill tone="info">{t("common.liveProbe")}</StatusPill>
        ) : null}
      </Row>
      <Row label={t("settings.model.relayState")} hint={backend.relay.detail}>
        <StatusPill tone={relayPillTone(backend.relay.state)}>{backend.relay.state}</StatusPill>
        {backend.relay.code !== "ok" && backend.relay.code !== "mock" ? (
          <StatusPill tone="neutral">{backend.relay.code}</StatusPill>
        ) : null}
        {backend.relay.simulated ? (
          <StatusPill tone="neutral">{t("common.stubMock")}</StatusPill>
        ) : backend.relay.liveProbe ? (
          <StatusPill tone="info">{t("common.liveProbe")}</StatusPill>
        ) : null}
      </Row>
      <div>
        <div className="gd-field-label">{t("settings.model.recipients")}</div>
        <RecipientList selection={onboarding.model} />
      </div>
      <Notice tone="info">
        {t("settings.model.notice")}{" "}
        <Button size="sm" variant="glass" onClick={() => onNavigate("onboarding")}>
          {t("settings.model.openOnboarding")}
        </Button>
      </Notice>
    </div>
  );
}

export function PermissionsSummaryPanel({ backend, onNavigate }: SettingsPanelProps) {
  const { t } = useI18n();
  const permissions = backend.permissions;
  const items = new Map(permissions.items.map((item) => [item.id, item]));
  const realProbe = backend.source === "tauri" && permissions.probed;
  return (
    <div className="gd-stack">
      <Row
        label={t("settings.permissions.probeSource")}
        hint={realProbe ? "Read-only OS preflight in the Tauri macOS build." : permissions.note}
      >
        <StatusPill tone={realProbe ? "info" : "warn"}>
          {realProbe ? t("common.realOsPreflight") : t("common.mockUnavailable")}
        </StatusPill>
        <Button
          size="sm"
          variant="glass"
          icon={<RefreshIcon />}
          loading={backend.refreshingPermissions}
          onClick={() => void backend.refreshPermissions()}
        >
          {t("settings.permissions.refresh")}
        </Button>
      </Row>
      {REQUIRED_PERMISSION_ORDER.map((id) => {
        const item = items.get(id);
        if (!item) return null;
        return (
          <Row key={id} label={item.label} hint={item.method}>
            <StatusPill
              tone={
                item.state === "granted"
                  ? "ok"
                  : item.state === "denied" || item.state === "error"
                    ? "bad"
                    : item.state === "notGranted"
                      ? "warn"
                      : "neutral"
              }
            >
              {item.state}
            </StatusPill>
          </Row>
        );
      })}
      <Row label={t("settings.permissions.driver")} hint={permissions.driverExtension.detail}>
        <StatusPill tone={permissions.driverExtension.state === "installed" ? "ok" : "neutral"}>
          {permissions.driverExtension.state}
        </StatusPill>
      </Row>
      <Notice tone="info">
        {t("settings.permissions.notice")}{" "}
        <Button size="sm" variant="glass" onClick={() => onNavigate("onboarding")}>
          {t("settings.permissions.open")}
        </Button>
      </Notice>
    </div>
  );
}

export function WindowsPanel({ backend, settings }: SettingsPanelProps) {
  return <NativePanelsPanel backend={backend} settings={settings} compact />;
}

export function AboutSummaryPanel({ backend, onNavigate }: SettingsPanelProps) {
  const { t } = useI18n();
  const source =
    backend.source === "mock"
      ? t("settings.about.mockTauri")
      : backend.status.liveProbe
        ? t("common.tauriBackendLive")
        : t("common.tauriBackend");
  return (
    <div className="gd-stack">
      <Row label={t("settings.about.version")} hint={backend.version.tauriVersion}>
        <StatusPill tone="neutral">
          {backend.status.appName} {backend.version.version}
        </StatusPill>
      </Row>
      <Row label={t("settings.about.backendSource")} hint={backend.status.backendWiring}>
        <StatusPill tone={backend.source === "mock" ? "warn" : "info"}>{source}</StatusPill>
      </Row>
      <Notice tone="info">
        {t("settings.about.notice")}{" "}
        <Button size="sm" variant="glass" onClick={() => onNavigate("about")}>
          {t("settings.about.open")}
        </Button>
      </Notice>
    </div>
  );
}
