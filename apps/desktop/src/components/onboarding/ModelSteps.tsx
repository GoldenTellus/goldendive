import { Button, Select } from "glisse";
import { DemoBanner, Notice, Row, StatusPill } from "../ui";
import { RecipientList } from "./RecipientList";
import type { OnboardingState } from "../../lib/onboarding";
import {
  applyLocalModelDefaults,
  evaluateConsent,
  updateModelSelection,
} from "../../lib/onboarding";
import { PROVIDER_OPTIONS, type RecipientScope } from "../../lib/recipients";

const SCOPE_LABELS: Record<RecipientScope, string> = {
  planner: "Planner model",
  live: "Live voice model",
  stt: "Speech-to-text",
  decider: "Risk decider",
  key: "API key storage",
};

function ReconsentWarning({ state, onGoToStep }: { state: OnboardingState; onGoToStep?: (index: number) => void }) {
  const validity = evaluateConsent(state);
  if (validity.valid) return null;
  return (
    <Notice tone="warn">
      Recipients changed since the stored consent — this consent is invalid until re-approved. Return to the disclosure
      step to re-consent before continuing.
      {onGoToStep ? (
        <div style={{ marginTop: 8 }}>
          <Button size="sm" variant="glass" onClick={() => onGoToStep(1)}>
            Go to disclosure &amp; consent
          </Button>
        </div>
      ) : null}
    </Notice>
  );
}

export function ByokStep({
  state,
  onChange,
  onGoToStep,
}: {
  state: OnboardingState;
  onChange: (next: OnboardingState) => void;
  onGoToStep?: (index: number) => void;
}) {
  const scopes: RecipientScope[] = ["planner", "live", "stt", "decider", "key"];
  return (
    <div className="gd-stack">
      <DemoBanner>
        Provider selection only. API key entry and Keychain storage are not wired in this shell; no key is requested or
        stored here.
      </DemoBanner>
      <ReconsentWarning state={state} onGoToStep={onGoToStep} />
      {scopes.map((scope) => (
        <Row key={scope} label={SCOPE_LABELS[scope]} hint={`Current provider for ${scope}. Changing a recipient invalidates consent.`}>
          <Select
            aria-label={`${SCOPE_LABELS[scope]} provider`}
            value={state.model[scope]}
            onValueChange={(value) => onChange(updateModelSelection(state, { ...state.model, [scope]: value }))}
            items={PROVIDER_OPTIONS[scope].map((option) => ({ value: option.value, label: option.label }))}
          />
        </Row>
      ))}
      <div>
        <div className="gd-field-label" style={{ marginBottom: 6 }}>
          Recipients for this selection
        </div>
        <RecipientList selection={state.model} showScopes />
      </div>
      <Notice tone="info">
        BYOK uses your own provider keys. Keys belong in macOS Keychain (or env injection) in the full backend; this shell
        never writes keys to disk, localStorage or logs. No account, credits or official cloud is required.
      </Notice>
    </div>
  );
}

export function LocalModelStep({
  state,
  onChange,
  onGoToStep,
}: {
  state: OnboardingState;
  onChange: (next: OnboardingState) => void;
  onGoToStep?: (index: number) => void;
}) {
  const usingLocalPlanner = state.model.planner === "local-ollama";
  const validity = evaluateConsent(state);
  return (
    <div className="gd-stack">
      <ReconsentWarning state={state} onGoToStep={onGoToStep} />
      <div className="gd-field-value">
        <div className="gd-field-label">Local model (optional)</div>
        <div className="gd-field-content">
          <div className="gd-task-row-top">
            <div>
              <div className="gd-task-title">Ollama · qwen3-vl:4b-instruct (loopback)</div>
              <div className="gd-task-meta">Suggested local planner + local decider; no external recipient.</div>
            </div>
            <StatusPill tone="warn">not installed · download wiring pending</StatusPill>
          </div>
          <div className="gd-hint" style={{ marginTop: 8 }}>
            Local model download, SHA verification, runtime install and cancellation are not implemented in this shell.
            No fake progress or success is shown. Selecting local defaults only updates the provider configuration.
          </div>
        </div>
      </div>
      <div className="gd-button-row">
        <Button
          size="sm"
          variant={usingLocalPlanner ? "glass" : "filled"}
          onClick={() => onChange(applyLocalModelDefaults(state))}
          disabled={usingLocalPlanner && state.model.live === "off"}
        >
          {usingLocalPlanner ? "Local defaults applied" : "Use local-only defaults"}
        </Button>
        <StatusPill tone={usingLocalPlanner ? "ok" : "neutral"}>
          planner: {state.model.planner} · live: {state.model.live}
        </StatusPill>
      </div>
      <div>
        <div className="gd-field-label" style={{ marginBottom: 6 }}>
          Recipients after current selection ({validity.recipients.length})
        </div>
        <RecipientList selection={state.model} showScopes />
      </div>
      <Notice tone="info">
        Loopback/local models are excluded from disclosure recipients. Selecting local defaults can shrink the recipient
        set; if you already consented to external recipients, re-consent is required before continuing.
      </Notice>
    </div>
  );
}
