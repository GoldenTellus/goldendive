import { Button } from "glisse";
import type { BackendSnapshot } from "../../hooks/useBackend";
import {
  OWNER_STEPS,
  REQUIRED_PERMISSION_ORDER,
  type DriverExtensionStatus,
  type PermissionItem,
  type PermissionStateValue,
} from "../../lib/bridge";
import { Notice, StatusPill } from "../ui";
import { RefreshIcon } from "../icons";
import { useI18n } from "../../hooks/useI18n";
import type { MessageKey } from "../../lib/i18n";

const STATE_KEYS: Record<PermissionStateValue, MessageKey> = {
  granted: "permissions.state.granted",
  notGranted: "permissions.state.notGranted",
  denied: "permissions.state.denied",
  notDetermined: "permissions.state.notDetermined",
  restricted: "permissions.state.restricted",
  unknown: "permissions.state.unknown",
  unsupported: "permissions.state.unsupported",
  error: "permissions.state.error",
};

function stateTone(state: PermissionStateValue) {
  if (state === "granted") return "ok" as const;
  if (state === "denied" || state === "error") return "bad" as const;
  if (state === "notGranted" || state === "notDetermined" || state === "restricted") return "warn" as const;
  return "neutral" as const;
}

function driverTone(state: DriverExtensionStatus["state"]) {
  if (state === "installed") return "ok" as const;
  if (state === "partial") return "warn" as const;
  if (state === "notDetected") return "neutral" as const;
  return "neutral" as const;
}

function formatCheckedAt(ms: number | null): string {
  if (ms === null) return "never probed";
  return new Date(ms).toLocaleString();
}

function PermissionRow({ item, index }: { item: PermissionItem; index: number }) {
  const { t } = useI18n();
  return (
    <div className="gd-permission-item" data-testid={`permission-${item.id}`}>
      <div className="gd-permission-top">
        <div>
          <strong>
            {index + 1}. {item.label}
          </strong>{" "}
          <span className="gd-mono gd-code">{item.id}</span>
        </div>
        <div className="gd-card-right">
          <StatusPill tone={stateTone(item.state)}>{t(STATE_KEYS[item.state])}</StatusPill>
          <StatusPill tone={item.probed ? "info" : "neutral"}>
            {item.probed ? t("common.probed") : t("common.notProbed")}
          </StatusPill>
        </div>
      </div>
      <div className="gd-hint">
        <div>
          {t("permissions.method")} <span className="gd-mono">{item.method}</span>
        </div>
        <div>{item.detail}</div>
        <div>
          <strong>{t("permissions.ownerStep")}</strong> {item.ownerStep}
        </div>
      </div>
    </div>
  );
}

export function PermissionsPanel({ backend }: { backend: BackendSnapshot }) {
  const { t } = useI18n();
  const permissions = backend.permissions;
  const itemsById = new Map(permissions.items.map((item) => [item.id, item]));
  const ordered = REQUIRED_PERMISSION_ORDER.map((id) => itemsById.get(id)).filter(
    (item): item is PermissionItem => Boolean(item),
  );
  const driver = permissions.driverExtension;
  const isMock = backend.source === "mock";
  const realProbe = backend.source === "tauri" && permissions.probed;

  return (
    <div className="gd-stack" data-testid="permissions-panel">
      <div className="gd-toolbar-row" style={{ marginBottom: 0 }}>
        <Button
          size="sm"
          variant="filled"
          icon={<RefreshIcon />}
          loading={backend.refreshingPermissions}
          onClick={() => void backend.refreshPermissions()}
        >
          {t("permissions.refreshProbe")}
        </Button>
        <StatusPill tone={realProbe ? "info" : "warn"}>
          {realProbe ? t("common.realOsPreflight") : isMock ? t("common.mockWebPreview") : "preflight unavailable"}
        </StatusPill>
        <StatusPill tone="neutral">{t("permissions.platform", { platform: permissions.platform })}</StatusPill>
        <StatusPill tone="neutral">{t("permissions.checked", { value: formatCheckedAt(permissions.checkedAtMs) })}</StatusPill>
        {permissions.simulated ? <StatusPill tone="warn">{t("common.simulated")}</StatusPill> : null}
      </div>

      {realProbe ? (
        <Notice tone="info">{t("permissions.preflightNotice")}</Notice>
      ) : (
        <Notice tone="warn">{t("permissions.mockNotice", { note: permissions.note })}</Notice>
      )}

      <div>
        <div className="gd-field-label" style={{ marginBottom: 6 }}>
          {t("permissions.requiredTcc")}
        </div>
        <div className="gd-permission-list">
          {ordered.map((item, index) => (
            <PermissionRow key={item.id} item={item} index={index} />
          ))}
        </div>
        <div className="gd-hint" style={{ marginTop: 8 }}>
          {t("permissions.dragHint")}
        </div>
      </div>

      <div className="gd-permission-item" data-testid="permission-driver-extension">
        <div className="gd-permission-top">
          <div>
            <strong>{t("permissions.driver")}</strong> <span className="gd-mono gd-code">org.pqrs</span>
          </div>
          <div className="gd-card-right">
            <StatusPill tone={driverTone(driver.state)}>{driver.state}</StatusPill>
            <StatusPill tone={driver.probed ? "info" : "neutral"}>
              {driver.probed ? t("common.probed") : t("common.notProbed")}
            </StatusPill>
          </div>
        </div>
        <div className="gd-hint">
          <div>{driver.detail}</div>
          {driver.detectedPaths.length > 0 ? (
            <div>
              {t("permissions.detectedPaths")}{" "}
              <span className="gd-mono">{driver.detectedPaths.join(", ")}</span>
            </div>
          ) : null}
          <div>
            <strong>{t("permissions.ownerStep")}</strong> {driver.approvalNote}
          </div>
          <div>{t("permissions.driverNote")}</div>
        </div>
      </div>

      <div className="gd-hint">
        {t("permissions.footHint", { note: OWNER_STEPS.inputMonitoring })}
      </div>
    </div>
  );
}
