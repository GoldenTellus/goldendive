import { useEffect, useState } from "react";
import { Button, Checkbox } from "glisse";
import { Notice, StatusPill } from "../ui";
import { RecipientList } from "./RecipientList";
import type { OnboardingState } from "../../lib/onboarding";
import { acknowledgeConsent, evaluateConsent, revokeConsent } from "../../lib/onboarding";
import { useI18n } from "../../hooks/useI18n";

export function ConsentStep({
  state,
  onChange,
}: {
  state: OnboardingState;
  onChange: (next: OnboardingState) => void;
}) {
  const { t } = useI18n();
  const validity = evaluateConsent(state);
  const recipientKey = validity.recipients.join("|");
  const [checked, setChecked] = useState(false);

  useEffect(() => {
    // Any recipient change requires a fresh explicit acknowledgement.
    setChecked(false);
  }, [recipientKey]);

  useEffect(() => {
    if (!validity.valid) setChecked(false);
  }, [validity.valid]);

  function recordConsent() {
    if (!checked) return;
    onChange(acknowledgeConsent(state));
  }

  return (
    <div className="gd-stack">
      <div className="gd-field-value">
        <div className="gd-field-label">{t("consent.label")}</div>
        <div className="gd-field-content">{t("consent.body")}</div>
      </div>

      <div>
        <div className="gd-field-label" style={{ marginBottom: 6 }}>
          {t("consent.recipientsLabel")}
        </div>
        <RecipientList selection={state.model} showScopes />
      </div>

      {state.consent && validity.valid ? (
        <Notice tone="ok">
          {t("consent.recorded", {
            at: state.consent.agreedAt || "an earlier time",
            count: validity.recipients.length || 0,
            version: state.consent.disclosureVersion,
          })}
          <div style={{ marginTop: 8 }}>
            <Button size="sm" variant="glass" onClick={() => onChange(revokeConsent(state))}>
              {t("consent.revoke")}
            </Button>
          </div>
        </Notice>
      ) : (
        <>
          {validity.reason === "recipientsChanged" ? (
            <Notice tone="warn">
              {t("consent.changed", {
                stored: (validity.storedRecipients ?? []).join(", ") || "none",
                current: validity.recipients.join(", ") || "none",
              })}
            </Notice>
          ) : null}
          {validity.reason === "staleVersion" ? (
            <Notice tone="warn">{t("consent.stale")}</Notice>
          ) : null}
          {state.legacyConsentInvalidated ? (
            <Notice tone="warn">{t("consent.legacy")}</Notice>
          ) : null}
          <div className="gd-field-value">
            <label className="gd-inline-switch" style={{ alignItems: "flex-start" }}>
              <Checkbox
                aria-label={t("consent.checkboxAria")}
                checked={checked}
                onCheckedChange={(value) => setChecked(Boolean(value))}
              />
              <span>{t("consent.checkbox", { count: validity.recipients.length })}</span>
            </label>
          </div>
          <div className="gd-button-row">
            <Button variant="filled" onClick={recordConsent} disabled={!checked} data-testid="record-consent">
              {t("consent.record")}
            </Button>
            <StatusPill tone={validity.valid ? "ok" : "bad"}>
              {validity.valid ? t("consent.valid") : t("consent.requiredContinue")}
            </StatusPill>
          </div>
        </>
      )}

      <div className="gd-hint">{t("consent.hint")}</div>
    </div>
  );
}
