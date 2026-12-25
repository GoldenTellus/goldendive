import { Button } from "glisse";
import type { PendingApproval } from "../../lib/session";
import {
  describePendingApproval,
  pendingRemainingSeconds,
} from "../../lib/session";
import { Notice, StatusPill } from "../ui";

export interface SessionApprovalCardProps {
  pending: PendingApproval;
  disabled?: boolean;
  busy?: boolean;
  onApprove: (approvalId: string, approved: boolean) => void;
}

export function SessionApprovalCard({ pending, disabled = false, busy = false, onApprove }: SessionApprovalCardProps) {
  const remaining = pendingRemainingSeconds(pending);
  const blocked = disabled || busy || pending.expired;
  return (
    <div className="gd-preview-card" style={{ marginTop: 12 }} data-testid="session-approval" role="group" aria-label="Pending approval">
      <div className="gd-task-row-top">
        <div style={{ minWidth: 0 }}>
          <div className="gd-task-title">
            {pending.driveConsent ? "Drive consent required" : "Approval required"} · {pending.name}
          </div>
          <div className="gd-task-meta">{describePendingApproval(pending)}</div>
        </div>
        <StatusPill tone={pending.expired ? "bad" : "warn"}>
          {pending.expired ? "expired → deny" : `${remaining}s remaining`}
        </StatusPill>
      </div>

      <div className="gd-hint" style={{ marginTop: 6 }}>
        Approval window: {pending.approvalSeconds}s (5–900, default 300). Timeout counts as deny. Rust SafetyGate decides;
        this UI only reports your explicit Allow/Deny choice.
      </div>
      {pending.secureField ? (
        <Notice tone="warn">Secure field: plaintext is never shown; password fills use Keychain-only paths (not wired here).</Notice>
      ) : null}
      {pending.expired ? (
        <Notice tone="bad">Approval expired; the backend treats timeout as deny. Stop the task to clear it.</Notice>
      ) : null}
      <div className="gd-button-row" style={{ marginTop: 10 }}>
        <Button
          variant="filled"
          data-testid="session-approve-allow"
          disabled={blocked}
          loading={busy}
          onClick={() => onApprove(pending.approvalId, true)}
        >
          Allow once
        </Button>
        <Button
          variant="glass"
          data-testid="session-approve-deny"
          disabled={disabled || busy || pending.expired}
          onClick={() => onApprove(pending.approvalId, false)}
        >
          Deny
        </Button>
        <StatusPill tone="neutral">secureField={String(pending.secureField)}</StatusPill>
      </div>
    </div>
  );
}
