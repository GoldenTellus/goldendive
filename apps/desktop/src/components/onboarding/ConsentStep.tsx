import { useEffect, useState } from "react";
import { Button, Checkbox } from "glisse";
import { Notice, StatusPill } from "../ui";
import { RecipientList } from "./RecipientList";
import { DISCLOSURE_VERSION, type OnboardingState } from "../../lib/onboarding";
import { acknowledgeConsent, evaluateConsent, revokeConsent } from "../../lib/onboarding";
import { useI18n } from "../../hooks/useI18n";
import { createBridge } from "../../lib/bridge";
import { backendConsentMismatch, type ConsentStatusView } from "../../lib/consent";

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
  const [busy, setBusy] = useState(false);
  const [backendError, setBackendError] = useState<string | null>(null);
  const [backend, setBackend] = useState<ConsentStatusView | null>(null);

  useEffect(() => {
    let cancelled = false;
    void createBridge()
      .getConsentStatus()
      .then((result) => {
        if (!cancelled) setBackend(result.data);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    // Any recipient change requires a fresh explicit acknowledgement.
    setChecked(false);
  }, [recipientKey]);

  useEffect(() => {
    if (!validity.valid) setChecked(false);
  }, [validity.valid]);

  async function persistConsent(next: OnboardingState): Promise<boolean> {
    setBusy(true);
    const result = await createBridge().recordConsent(
      next.consent?.recipients ?? [],
      next.consent?.disclosureVersion ?? DISCLOSURE_VERSION,
    );
    setBusy(false);
    setBackend(result.data);
    // The Tauri backend is authoritative; a failed backend write must not be
    // reported as recorded. The web preview has no backend and stays a demo.
    if (result.source === "tauri" && (result.error || !result.data.valid)) {
      setBackendError(result.error ?? result.data.error ?? "backend rejected consent");
      return false;
    }
    setBackendError(null);
    return true;
  }

  async function recordConsent() {
    if (!checked || busy) return;
    const next = acknowledgeConsent(state);
    if (await persistConsent(next)) onChange(next);
  }

  async function syncConsent() {
    if (busy) return;
    const next = acknowledgeConsent(state);
    if (await persistConsent(next)) onChange(next);
  }

  async function revoke() {
    if (busy) return;
    setBusy(true);
    const result = await createBridge().revokeConsent();
    setBusy(false);
    setBackend(result.data);
    if (result.source === "tauri" && result.error) {
      setBackendError(result.error);
      return;
    }
    setBackendError(null);
    onChange(revokeConsent(state));
  }

  const previewOnly = backend?.state === "mock";
  const backendMismatch = backendConsentMismatch(
    validity.valid,
    state.consent !== null,
    backend,
  );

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

      {backendError ? <Notice tone="bad">{backendError}</Notice> : null}
      {previewOnly && backend?.error ? <Notice tone="warn">{backend.error}</Notice> : null}
      {backendMismatch ? (
        <Notice tone="warn">
          {backend?.error ?? "Backend consent is missing or invalid; session and voice commands will refuse until re-recorded."}
          <div style={{ marginTop: 8 }}>
            <Button size="sm" variant="glass" loading={busy} onClick={() => void syncConsent()}>
              {t("consent.record")}
            </Button>
          </div>
        </Notice>
      ) : null}
      {state.consent && validity.valid ? (
        <Notice tone="ok">
          {t("consent.recorded", {
            at: state.consent.agreedAt || "an earlier time",
            count: validity.recipients.length || 0,
            version: state.consent.disclosureVersion,
          })}
          <div style={{ marginTop: 8 }}>
            <Button size="sm" variant="glass" loading={busy} onClick={() => void revoke()}>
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
            <Button variant="filled" loading={busy} onClick={() => void recordConsent()} disabled={!checked || busy} data-testid="record-consent">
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
