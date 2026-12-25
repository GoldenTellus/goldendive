import { Button } from "glisse";
import type { PendingApproval } from "../../lib/session";
import {
  pendingRemainingSeconds,
} from "../../lib/session";
import { Notice, StatusPill } from "../ui";
import { useI18n } from "../../hooks/useI18n";

export interface SessionApprovalCardProps {
  pending: PendingApproval;
  disabled?: boolean;
  busy?: boolean;
  onApprove: (approvalId: string, approved: boolean) => void;
}

export function SessionApprovalCard({ pending, disabled = false, busy = false, onApprove }: SessionApprovalCardProps) {
  const { t } = useI18n();
  const remaining = pendingRemainingSeconds(pending);
  const blocked = disabled || busy || pending.expired;
  const describe = [
    pending.driveConsent ? t("approval.describeDrive") : t("approval.describeSafety"),
    pending.app ? `${pending.name} ${t("approval.inApp", { app: pending.app })}` : pending.name,
    pending.reason || t("task.confirmationRequired"),
  ].join(" · ");
  return (
    <div
      className="gd-preview-card"
      style={{ marginTop: 12 }}
      data-testid="session-approval"
      role="group"
      aria-label={t("approval.aria")}
    >
      <div className="gd-task-row-top">
        <div style={{ minWidth: 0 }}>
          <div className="gd-task-title">
            {pending.driveConsent ? t("approval.driveConsent") : t("approval.required")} · {pending.name}
          </div>
          <div className="gd-task-meta">{describe}</div>
        </div>
        <StatusPill tone={pending.expired ? "bad" : "warn"}>
          {pending.expired ? t("approval.expired") : t("approval.remaining", { seconds: remaining })}
        </StatusPill>
      </div>

      <div className="gd-hint" style={{ marginTop: 6 }}>
        {t("approval.windowHint", { seconds: pending.approvalSeconds })}
      </div>
      {pending.secureField ? <Notice tone="warn">{t("approval.secureField")}</Notice> : null}
      {pending.expired ? <Notice tone="bad">{t("approval.expiredNotice")}</Notice> : null}
      <div className="gd-button-row" style={{ marginTop: 10 }}>
        <Button
          variant="filled"
          data-testid="session-approve-allow"
          disabled={blocked}
          loading={busy}
          onClick={() => onApprove(pending.approvalId, true)}
        >
          {t("approval.allow")}
        </Button>
        <Button
          variant="glass"
          data-testid="session-approve-deny"
          disabled={disabled || busy || pending.expired}
          onClick={() => onApprove(pending.approvalId, false)}
        >
          {t("approval.deny")}
        </Button>
        <StatusPill tone="neutral">secureField={String(pending.secureField)}</StatusPill>
      </div>
    </div>
  );
}
