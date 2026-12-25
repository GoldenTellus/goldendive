import { useState } from "react";
import { Button, Progress, SegmentedControl } from "glisse";
import type { BackendSnapshot } from "../hooks/useBackend";
import type { OnboardingState } from "../lib/onboarding";
import {
  ONBOARDING_STEPS,
  canGoToStep,
  currentStepIndex,
  evaluateConsent,
  goToStep,
  nextStep,
  onboardingProgress,
  previousStep,
} from "../lib/onboarding";
import { Card, DemoBanner, Notice, StatusPill } from "../components/ui";
import { LockIcon } from "../components/icons";
import { PermissionsPanel } from "../components/permissions/PermissionsPanel";
import { WelcomeStep } from "../components/onboarding/WelcomeStep";
import { ConsentStep } from "../components/onboarding/ConsentStep";
import { ByokStep, LocalModelStep } from "../components/onboarding/ModelSteps";
import { PermissionsStep } from "../components/onboarding/PermissionsStep";
import { VoiceStep } from "../components/onboarding/VoiceStep";
import { ShortcutsStep } from "../components/onboarding/ShortcutsStep";

export interface OnboardingScreenProps {
  onboarding: OnboardingState;
  onOnboardingChange: (next: OnboardingState) => void;
  backend: BackendSnapshot;
  resumeNotice: boolean;
}

type View = "flow" | "permissions";

export function OnboardingScreen({ onboarding, onOnboardingChange, backend, resumeNotice }: OnboardingScreenProps) {
  const [view, setView] = useState<View>("flow");
  const index = currentStepIndex(onboarding);
  const progress = onboardingProgress(onboarding);
  const consent = evaluateConsent(onboarding);
  const nextIndex = index + 1;
  const canNext = nextIndex < ONBOARDING_STEPS.length && canGoToStep(onboarding, nextIndex);
  const blockingGate = ONBOARDING_STEPS.slice(0, nextIndex).find(
    (step) =>
      step.gate &&
      (step.id === "consent" ? !consent.valid || !onboarding.seen.consent : !onboarding.permissionsReviewed),
  );
  const completed = onboarding.completedAt !== null && progress.completed;

  function goToStepIndex(target: number) {
    onOnboardingChange(goToStep(onboarding, target));
  }

  return (
    <div className="gd-grid">
      <div className="gd-grid-wide">
        <Card
          title="Permissions & onboarding"
          subtitle="7-step onboarding flow with required gates and macOS permission status"
          badge={
            <div className="gd-card-right">
              {completed ? <StatusPill tone="ok">onboarding complete</StatusPill> : <StatusPill tone="warn">onboarding incomplete</StatusPill>}
              <StatusPill tone={consent.valid ? "ok" : "bad"}>
                {consent.valid ? "consent recorded" : "consent required"}
              </StatusPill>
            </div>
          }
          testId="onboarding-screen"
        >
          <SegmentedControl
            aria-label="Permissions and onboarding view"
            value={view}
            onValueChange={(value) => setView(value as View)}
            items={[
              { value: "flow", label: "Onboarding (7 steps)" },
              { value: "permissions", label: "Permission status (4 + driver)" },
            ]}
          />

          {view === "permissions" ? (
            <div className="gd-stack" style={{ marginTop: 14 }}>
              <DemoBanner>
                Read-only macOS preflight is real in the Tauri macOS build; all other permission grants, helpers and
                driver installs are owner steps only. This shell never triggers prompts or changes TCC.
              </DemoBanner>
              <PermissionsPanel backend={backend} />
            </div>
          ) : (
            <div className="gd-stack" style={{ marginTop: 14 }}>
              <DemoBanner>
                Onboarding progress and consent are saved to localStorage on every step. Restarting restores progress but
                never implies consent. Backend session creation and frame capture are not wired here; before consent the
                UI gate reports zero session / zero frames.
              </DemoBanner>

              {resumeNotice && !completed ? (
                <Notice tone="info">
                  Resumed saved onboarding progress ({progress.seenCount}/{progress.totalSteps} steps). Gates are
                  re-evaluated on every launch and any stale consent is rejected.
                </Notice>
              ) : null}
              {onboarding.legacyConsentInvalidated ? (
                <Notice tone="warn">
                  Old stored consent was not honored (legacy format). The disclosure step requires fresh explicit consent.
                </Notice>
              ) : null}
              {!consent.valid && consent.reason === "recipientsChanged" ? (
                <Notice tone="warn">
                  Recipients changed since consent was recorded. Re-consent is required before continuing.{" "}
                  <Button size="sm" variant="glass" onClick={() => goToStepIndex(1)}>
                    Review disclosure
                  </Button>
                </Notice>
              ) : null}

              <div className="gd-field-value">
                <div className="gd-task-row-top">
                  <div>
                    <div className="gd-field-label">Step {index + 1} of {ONBOARDING_STEPS.length}</div>
                    <div className="gd-field-content">
                      <strong>{ONBOARDING_STEPS[index].title}</strong>
                      {ONBOARDING_STEPS[index].gate ? " · required gate" : " · optional page"}
                    </div>
                  </div>
                  <StatusPill tone={consent.valid ? "ok" : "bad"}>
                    {consent.valid ? `${consent.recipients.length} external recipient(s)` : "sessions & frames blocked"}
                  </StatusPill>
                </div>
                <div style={{ marginTop: 8 }}>
                  <Progress value={progress.seenCount} max={progress.totalSteps} aria-label="Onboarding progress" />
                </div>
              </div>

              <div className="gd-step-rail" role="tablist" aria-label="Onboarding steps">
                {ONBOARDING_STEPS.map((step, idx) => {
                  const allowed = canGoToStep(onboarding, idx);
                  const isCurrent = idx === index;
                  const seen = onboarding.seen[step.id];
                  return (
                    <button
                      key={step.id}
                      type="button"
                      role="tab"
                      className={`gd-step-chip ${seen ? "gd-step-chip-seen" : ""}`}
                      aria-current={isCurrent ? "step" : undefined}
                      aria-selected={isCurrent}
                      disabled={!allowed}
                      title={!allowed ? "Complete the required gate first" : step.title}
                      onClick={() => goToStepIndex(idx)}
                    >
                      <span>{idx + 1}</span>
                      <span>{step.title}</span>
                      {step.gate ? <LockIcon /> : null}
                      {seen ? <span className="gd-hint">seen</span> : null}
                    </button>
                  );
                })}
              </div>

              <div className="gd-preview-card" role="tabpanel" aria-label={ONBOARDING_STEPS[index].title}>
                {onboarding.currentStep === "welcome" ? <WelcomeStep /> : null}
                {onboarding.currentStep === "consent" ? (
                  <ConsentStep state={onboarding} onChange={onOnboardingChange} />
                ) : null}
                {onboarding.currentStep === "byok" ? (
                  <ByokStep state={onboarding} onChange={onOnboardingChange} onGoToStep={goToStepIndex} />
                ) : null}
                {onboarding.currentStep === "localModel" ? (
                  <LocalModelStep state={onboarding} onChange={onOnboardingChange} onGoToStep={goToStepIndex} />
                ) : null}
                {onboarding.currentStep === "permissions" ? (
                  <PermissionsStep state={onboarding} onChange={onOnboardingChange} backend={backend} />
                ) : null}
                {onboarding.currentStep === "voice" ? (
                  <VoiceStep state={onboarding} onChange={onOnboardingChange} />
                ) : null}
                {onboarding.currentStep === "shortcuts" ? (
                  <ShortcutsStep state={onboarding} onChange={onOnboardingChange} />
                ) : null}
              </div>

              <div className="gd-button-row">
                <Button
                  size="sm"
                  variant="glass"
                  disabled={index === 0}
                  onClick={() => onOnboardingChange(previousStep(onboarding))}
                >
                  Back
                </Button>
                {nextIndex < ONBOARDING_STEPS.length ? (
                  <Button
                    size="sm"
                    variant="filled"
                    disabled={!canNext}
                    onClick={() => onOnboardingChange(nextStep(onboarding))}
                    data-testid="onboarding-next"
                  >
                    Continue to {ONBOARDING_STEPS[nextIndex].title}
                  </Button>
                ) : (
                  <span className="gd-hint">Finish with the button above. Gate status: {canGoToStep(onboarding, index) ? "ready" : "blocked"}.</span>
                )}
                {!canNext && blockingGate ? (
                  <span className="gd-hint">
                    Locked by required gate: {blockingGate.title}. {blockingGate.id === "consent" ? "Record explicit consent first." : "Review the permission steps first."}
                  </span>
                ) : null}
              </div>

              <div className="gd-hint">
                Gate pages cannot be skipped: consent must cover the current recipient set, and the permission gate must be
                reviewed before completion. Each page change is saved immediately.
              </div>
            </div>
          )}
        </Card>
      </div>
    </div>
  );
}
