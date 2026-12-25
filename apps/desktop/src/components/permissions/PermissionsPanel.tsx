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

const STATE_LABELS: Record<PermissionStateValue, string> = {
  granted: "granted",
  notGranted: "not granted",
  denied: "denied",
  notDetermined: "not determined",
  restricted: "restricted",
  unknown: "unknown (not probed)",
  unsupported: "unsupported on this platform",
  error: "probe error",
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
          <StatusPill tone={stateTone(item.state)}>{STATE_LABELS[item.state]}</StatusPill>
          <StatusPill tone={item.probed ? "info" : "neutral"}>{item.probed ? "probed" : "not probed"}</StatusPill>
        </div>
      </div>
      <div className="gd-hint">
        <div>
          Method: <span className="gd-mono">{item.method}</span>
        </div>
        <div>{item.detail}</div>
        <div>
          <strong>Owner step:</strong> {item.ownerStep}
        </div>
      </div>
    </div>
  );
}

export function PermissionsPanel({ backend }: { backend: BackendSnapshot }) {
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
          Refresh permission probe
        </Button>
        <StatusPill tone={realProbe ? "info" : "warn"}>
          {realProbe ? "real OS preflight" : isMock ? "mock / web preview" : "preflight unavailable"}
        </StatusPill>
        <StatusPill tone="neutral">platform: {permissions.platform}</StatusPill>
        <StatusPill tone="neutral">checked: {formatCheckedAt(permissions.checkedAtMs)}</StatusPill>
        {permissions.simulated ? <StatusPill tone="warn">simulated</StatusPill> : null}
      </div>

      {realProbe ? (
        <Notice tone="info">
          Read-only preflight only: AXIsProcessTrusted(), CGPreflightScreenCaptureAccess(),
          AVCaptureDevice.authorizationStatus(.audio) and CGPreflightListenEventAccess(). No system prompts, permission
          requests, driver installs or tccutil changes are executed.
        </Notice>
      ) : (
        <Notice tone="warn">
          {permissions.note} No permission state is claimed until the Tauri shell on macOS refreshes this panel.
        </Notice>
      )}

      <div>
        <div className="gd-field-label" style={{ marginBottom: 6 }}>
          Required TCC items — order: Accessibility → Screen Recording → Microphone → Input Monitoring
        </div>
        <div className="gd-permission-list">
          {ordered.map((item, index) => (
            <PermissionRow key={item.id} item={item} index={index} />
          ))}
        </div>
        <div className="gd-hint" style={{ marginTop: 8 }}>
          In the full native flow only Accessibility and Screen Recording are draggable; the permission HUD and the
          platform drag helper are separate implementations. The shell opens no system alert — follow the owner steps in
          System Settings.
        </div>
      </div>

      <div className="gd-permission-item" data-testid="permission-driver-extension">
        <div className="gd-permission-top">
          <div>
            <strong>Karabiner driver extension</strong> <span className="gd-mono gd-code">org.pqrs</span>
          </div>
          <div className="gd-card-right">
            <StatusPill tone={driverTone(driver.state)}>{driver.state}</StatusPill>
            <StatusPill tone={driver.probed ? "info" : "neutral"}>{driver.probed ? "probed" : "not probed"}</StatusPill>
          </div>
        </div>
        <div className="gd-hint">
          <div>{driver.detail}</div>
          {driver.detectedPaths.length > 0 ? (
            <div>
              Detected paths: <span className="gd-mono">{driver.detectedPaths.join(", ")}</span>
            </div>
          ) : null}
          <div>
            <strong>Owner step:</strong> {driver.approvalNote}
          </div>
          <div>
            Driver extension approval is owned by macOS System Settings. goldendive keeps any standalone Karabiner
            installation intact and never removes or reconfigures it from this shell.
          </div>
        </div>
      </div>

      <div className="gd-hint">
        The four TCC items plus the driver extension are shown in one place. Input Monitoring is a explicit fourth TCC
        item in goldendive (separate from Accessibility). {OWNER_STEPS.inputMonitoring}
      </div>
    </div>
  );
}
