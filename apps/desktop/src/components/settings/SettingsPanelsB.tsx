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

export function PointPanel({ settings, onChange, onNavigate }: SettingsPanelProps) {
  const point = settings.point;
  const update = (patch: Partial<typeof point>) =>
    onChange(updateSettings(settings, { point: { ...point, ...patch } }));
  return (
    <div className="gd-stack">
      <Row label="Point overlay enabled" hint="Default off; only triggered on explicit user request; batch ends after 10 minutes or on forward.">
        <Switch
          aria-label="Point overlay enabled"
          checked={point.enabled}
          onCheckedChange={(checked) => update({ enabled: checked })}
        />
      </Row>
      <Row label="Pointer context" hint="Skips goldendive's own ignore-mouse windows when resolving the pointer target.">
        <Switch
          aria-label="Point pointer context"
          checked={point.pointerContext}
          onCheckedChange={(checked) => update({ pointerContext: checked })}
        />
      </Row>
      <Row label="Ring duration" hint={`Clamped ${POINT_RING_MIN_SECONDS}–${POINT_RING_MAX_SECONDS}s; default 6s. Mark fade is fixed at ${POINT_MARK_FADE_MS / 1000}s.`}>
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
        Point panel is screenSaver level, nonactivating, click-through, never key, sharingType=.none. Batch window is{" "}
        {POINT_BATCH_MAX_MS / 60_000} minutes.{" "}
        <Button size="sm" variant="glass" onClick={() => onNavigate("point")}>
          Open Point overlay controls
        </Button>
      </Notice>
    </div>
  );
}

export function ModelOutputPanel({ settings, onChange, onboarding, backend, onNavigate }: SettingsPanelProps) {
  return (
    <div className="gd-stack">
      <Row
        label="Output card timeout"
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
      <Row label="Helper health" hint={backend.helper.detail}>
        <StatusPill tone={helperPillTone(backend.helper.state)}>{backend.helper.state}</StatusPill>
        {backend.helper.code !== "ok" && backend.helper.code !== "mock" ? (
          <StatusPill tone="neutral">{backend.helper.code}</StatusPill>
        ) : null}
        {backend.helper.simulated ? (
          <StatusPill tone="neutral">stub / mock</StatusPill>
        ) : backend.helper.liveProbe ? (
          <StatusPill tone="info">live probe</StatusPill>
        ) : null}
      </Row>
      <Row label="Relay state" hint={backend.relay.detail}>
        <StatusPill tone={relayPillTone(backend.relay.state)}>{backend.relay.state}</StatusPill>
        {backend.relay.code !== "ok" && backend.relay.code !== "mock" ? (
          <StatusPill tone="neutral">{backend.relay.code}</StatusPill>
        ) : null}
        {backend.relay.simulated ? (
          <StatusPill tone="neutral">stub / mock</StatusPill>
        ) : backend.relay.liveProbe ? (
          <StatusPill tone="info">live probe</StatusPill>
        ) : null}
      </Row>
      <div>
        <div className="gd-field-label">Current recipient set (from onboarding)</div>
        <RecipientList selection={onboarding.model} />
      </div>
      <Notice tone="info">
        BYOK provider config.json editing is available in the BYOK Providers section (env var names only; raw keys are
        never stored). Relay arm/disarm and Keychain key storage are still not wired in this shell.{" "}
        <Button size="sm" variant="glass" onClick={() => onNavigate("onboarding")}>
          Open onboarding model steps
        </Button>
      </Notice>
    </div>
  );
}

export function PermissionsSummaryPanel({ backend, onNavigate }: SettingsPanelProps) {
  const permissions = backend.permissions;
  const items = new Map(permissions.items.map((item) => [item.id, item]));
  const realProbe = backend.source === "tauri" && permissions.probed;
  return (
    <div className="gd-stack">
      <Row
        label="Probe source"
        hint={realProbe ? "Read-only OS preflight in the Tauri macOS build." : permissions.note}
      >
        <StatusPill tone={realProbe ? "info" : "warn"}>{realProbe ? "real OS preflight" : "mock / unavailable"}</StatusPill>
        <Button
          size="sm"
          variant="glass"
          icon={<RefreshIcon />}
          loading={backend.refreshingPermissions}
          onClick={() => void backend.refreshPermissions()}
        >
          Refresh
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
      <Row label="Karabiner driver extension" hint={permissions.driverExtension.detail}>
        <StatusPill tone={permissions.driverExtension.state === "installed" ? "ok" : "neutral"}>
          {permissions.driverExtension.state}
        </StatusPill>
      </Row>
      <Notice tone="info">
        Driver extension approval and TCC grants are owner steps only; this shell never prompts, installs drivers or runs
        tccutil.{" "}
        <Button size="sm" variant="glass" onClick={() => onNavigate("onboarding")}>
          Open Permissions & onboarding
        </Button>
      </Notice>
    </div>
  );
}

export function WindowsPanel({ backend, settings }: SettingsPanelProps) {
  return <NativePanelsPanel backend={backend} settings={settings} compact />;
}

export function AboutSummaryPanel({ backend, onNavigate }: SettingsPanelProps) {
  const source = backend.source === "mock" ? "Web preview mock (Tauri unavailable)" : backend.status.liveProbe ? "Tauri backend · live helper/relay probes" : "Tauri backend";
  return (
    <div className="gd-stack">
      <Row label="Version" hint={backend.version.tauriVersion}>
        <StatusPill tone="neutral">
          {backend.status.appName} {backend.version.version}
        </StatusPill>
      </Row>
      <Row label="Backend source" hint={backend.status.backendWiring}>
        <StatusPill tone={backend.source === "mock" ? "warn" : "info"}>{source}</StatusPill>
      </Row>
      <Notice tone="info">
        No remote telemetry; logs and diagnostics are local-only.{" "}
        <Button size="sm" variant="glass" onClick={() => onNavigate("about")}>
          Open About & diagnostics
        </Button>
      </Notice>
    </div>
  );
}
