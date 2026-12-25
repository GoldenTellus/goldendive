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
import { useI18n } from "../../hooks/useI18n";

const SCOPE_KEYS: Record<RecipientScope, "scope.planner" | "scope.live" | "scope.stt" | "scope.decider" | "scope.key"> = {
  planner: "scope.planner",
  live: "scope.live",
  stt: "scope.stt",
  decider: "scope.decider",
  key: "scope.key",
};

function ReconsentWarning({ state, onGoToStep }: { state: OnboardingState; onGoToStep?: (index: number) => void }) {
  const { t } = useI18n();
  const validity = evaluateConsent(state);
  if (validity.valid) return null;
  return (
    <Notice tone="warn">
      {t("byokStep.consentWarning")}
      {onGoToStep ? (
        <div style={{ marginTop: 8 }}>
          <Button size="sm" variant="glass" onClick={() => onGoToStep(1)}>
            {t("byokStep.goDisclosure")}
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
  const { t } = useI18n();
  const scopes: RecipientScope[] = ["planner", "live", "stt", "decider", "key"];
  return (
    <div className="gd-stack">
      <DemoBanner>{t("byokStep.demo")}</DemoBanner>
      <ReconsentWarning state={state} onGoToStep={onGoToStep} />
      {scopes.map((scope) => {
        const label = t(SCOPE_KEYS[scope]);
        return (
          <Row key={scope} label={label} hint={t("byokStep.providerHint", { scope })}>
            <Select
              aria-label={t("byokStep.providerAria", { scope: label })}
              value={state.model[scope]}
              onValueChange={(value) => onChange(updateModelSelection(state, { ...state.model, [scope]: value }))}
              items={PROVIDER_OPTIONS[scope].map((option) => ({ value: option.value, label: option.label }))}
            />
          </Row>
        );
      })}
      <div>
        <div className="gd-field-label" style={{ marginBottom: 6 }}>
          {t("byokStep.recipientsLabel")}
        </div>
        <RecipientList selection={state.model} showScopes />
      </div>
      <Notice tone="info">{t("byokStep.notice")}</Notice>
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
  const { t } = useI18n();
  const usingLocalPlanner = state.model.planner === "local-ollama";
  const validity = evaluateConsent(state);
  return (
    <div className="gd-stack">
      <ReconsentWarning state={state} onGoToStep={onGoToStep} />
      <div className="gd-field-value">
        <div className="gd-field-label">{t("localStep.label")}</div>
        <div className="gd-field-content">
          <div className="gd-task-row-top">
            <div>
              <div className="gd-task-title">Ollama · qwen3-vl:4b-instruct (loopback)</div>
              <div className="gd-task-meta">{t("localStep.meta")}</div>
            </div>
            <StatusPill tone="warn">{t("localStep.notInstalled")}</StatusPill>
          </div>
          <div className="gd-hint" style={{ marginTop: 8 }}>
            {t("localStep.hint")}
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
          {usingLocalPlanner ? t("localStep.applied") : t("localStep.set")}
        </Button>
        <StatusPill tone={usingLocalPlanner ? "ok" : "neutral"}>
          planner: {state.model.planner} · live: {state.model.live}
        </StatusPill>
      </div>
      <div>
        <div className="gd-field-label" style={{ marginBottom: 6 }}>
          {t("localStep.recipientsLabel", { count: validity.recipients.length })}
        </div>
        <RecipientList selection={state.model} showScopes />
      </div>
      <Notice tone="info">{t("localStep.notice")}</Notice>
    </div>
  );
}
