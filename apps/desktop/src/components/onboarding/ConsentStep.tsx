import { useEffect, useState } from "react";
import { Button, Checkbox } from "glisse";
import { Notice, StatusPill } from "../ui";
import { RecipientList } from "./RecipientList";
import type { OnboardingState } from "../../lib/onboarding";
import { acknowledgeConsent, evaluateConsent, revokeConsent } from "../../lib/onboarding";

export function ConsentStep({
  state,
  onChange,
}: {
  state: OnboardingState;
  onChange: (next: OnboardingState) => void;
}) {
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
        <div className="gd-field-label">First-use disclosure (required gate)</div>
        <div className="gd-field-content">
          goldendive can only create a session and capture screen frames after you explicitly consent. Before consent,
          this shell creates <strong>zero sessions</strong> and captures <strong>zero frames</strong>. Voice input, screen
          context and task actions are sent only to the recipients listed below. Loopback and local models (Ollama,
          Whisper, local decider, macOS Keychain) are never listed as recipients.
        </div>
      </div>

      <div>
        <div className="gd-field-label" style={{ marginBottom: 6 }}>
          Current recipients (union of planner / live / STT / decider / key)
        </div>
        <RecipientList selection={state.model} showScopes />
      </div>

      {state.consent && validity.valid ? (
        <Notice tone="ok">
          Consent recorded at {state.consent.agreedAt || "an earlier time"} for {validity.recipients.length || 0} external
          recipient(s). Disclosure version {state.consent.disclosureVersion}. Any recipient change invalidates this consent
          and requires re-consent.
          <div style={{ marginTop: 8 }}>
            <Button size="sm" variant="glass" onClick={() => onChange(revokeConsent(state))}>
              Revoke consent
            </Button>
          </div>
        </Notice>
      ) : (
        <>
          {validity.reason === "recipientsChanged" ? (
            <Notice tone="warn">
              Recipients changed since the stored consent. Stored:{" "}
              <span className="gd-mono">{(validity.storedRecipients ?? []).join(", ") || "none"}</span>. Current:{" "}
              <span className="gd-mono">{validity.recipients.join(", ") || "none"}</span>. Re-consent is required.
            </Notice>
          ) : null}
          {validity.reason === "staleVersion" ? (
            <Notice tone="warn">Stored consent uses an older disclosure version; re-consent is required.</Notice>
          ) : null}
          {state.legacyConsentInvalidated ? (
            <Notice tone="warn">
              Stored consent from an older format was not honored. Please review this disclosure and consent again.
            </Notice>
          ) : null}
          <div className="gd-field-value">
            <label className="gd-inline-switch" style={{ alignItems: "flex-start" }}>
              <Checkbox
                aria-label="Consent to share with the listed recipients"
                checked={checked}
                onCheckedChange={(value) => setChecked(Boolean(value))}
              />
              <span>
                I have read the disclosure and consent to share screen context, voice and task actions with the{" "}
                <strong>{validity.recipients.length}</strong> recipient(s) above. I understand that timeout or rejection
                always counts and that I can revoke consent at any time.
              </span>
            </label>
          </div>
          <div className="gd-button-row">
            <Button variant="filled" onClick={recordConsent} disabled={!checked} data-testid="record-consent">
              Record consent for these recipients
            </Button>
            <StatusPill tone={validity.valid ? "ok" : "bad"}>
              {validity.valid ? "consent valid" : "consent required to continue"}
            </StatusPill>
          </div>
        </>
      )}

      <div className="gd-hint">
        This step cannot be skipped. Progress is saved locally on every step; restarting the app restores progress but
        never implies consent — an absent or stale stored consent always sends you back to this gate.
      </div>
    </div>
  );
}
