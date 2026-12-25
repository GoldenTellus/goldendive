import { computeRecipients, recipientBreakdown, type ModelSelection } from "../../lib/recipients";
import { StatusPill } from "../ui";
import { useI18n } from "../../hooks/useI18n";

export function RecipientList({ selection, showScopes = false }: { selection: ModelSelection; showScopes?: boolean }) {
  const { t } = useI18n();
  const breakdown = recipientBreakdown(selection);
  const recipients = computeRecipients(selection);
  if (recipients.length === 0) {
    return (
      <div className="gd-field-content" data-testid="recipient-list">
        <StatusPill tone="ok">{t("recipients.none")}</StatusPill>{" "}
        <span className="gd-hint">{t("recipients.noneHint")}</span>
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
              <span className="gd-hint">{t("recipients.scopes", { scopes: entry.scopes.join(", ") })}</span>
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
