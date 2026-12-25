import { computeRecipients, recipientBreakdown, type ModelSelection } from "../../lib/recipients";
import { StatusPill } from "../ui";

export function RecipientList({ selection, showScopes = false }: { selection: ModelSelection; showScopes?: boolean }) {
  const breakdown = recipientBreakdown(selection);
  const recipients = computeRecipients(selection);
  if (recipients.length === 0) {
    return (
      <div className="gd-field-content" data-testid="recipient-list">
        <StatusPill tone="ok">no external recipients</StatusPill>{" "}
        <span className="gd-hint">All providers are local or loopback; loopback/local models are never listed.</span>
      </div>
    );
  }
  return (
    <div data-testid="recipient-list">
      {showScopes ? (
        <ul className="gd-list">
          {breakdown.map((entry) => (
            <li key={entry.host} className="gd-list-item gd-mark-row">
              <span className="gd-mono">{entry.host}</span>
              <span className="gd-hint">scopes: {entry.scopes.join(", ")}</span>
            </li>
          ))}
        </ul>
      ) : (
        <div className="gd-button-row">
          {recipients.map((host) => (
            <StatusPill key={host} tone="info">
              {host}
            </StatusPill>
          ))}
        </div>
      )}
    </div>
  );
}
