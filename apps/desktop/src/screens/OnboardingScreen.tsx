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
import { useI18n } from "../hooks/useI18n";
import type { MessageKey } from "../lib/i18n";

export interface OnboardingScreenProps {
  onboarding: OnboardingState;
  onOnboardingChange: (next: OnboardingState) => void;
  backend: BackendSnapshot;
  resumeNotice: boolean;
}

type View = "flow" | "permissions";

export function OnboardingScreen({ onboarding, onOnboardingChange, backend, resumeNotice }: OnboardingScreenProps) {
  const { t } = useI18n();
  const stepTitle = (id: string) => t(`onboarding.step.${id}` as MessageKey);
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
          title={t("onboarding.title")}
          subtitle={t("onboarding.subtitle")}
          badge={
            <div className="gd-card-right">
              {completed ? <StatusPill tone="ok">{t("app.onboardingComplete")}</StatusPill> : <StatusPill tone="warn">{t("app.onboardingIncomplete")}</StatusPill>}
              <StatusPill tone={consent.valid ? "ok" : "bad"}>
                {consent.valid ? t("app.consentRecorded") : t("app.consentRequired")}
              </StatusPill>
            </div>
          }
          testId="onboarding-screen"
        >
          <SegmentedControl
            aria-label={t("onboarding.viewAria")}
            value={view}
            onValueChange={(value) => setView(value as View)}
            items={[
              { value: "flow", label: t("onboarding.viewFlow") },
              { value: "permissions", label: t("onboarding.viewPermissions") },
            ]}
          />

          {view === "permissions" ? (
            <div className="gd-stack" style={{ marginTop: 14 }}>
              <DemoBanner>{t("onboarding.demoPermissions")}</DemoBanner>
              <PermissionsPanel backend={backend} />
            </div>
          ) : (
            <div className="gd-stack" style={{ marginTop: 14 }}>
              <DemoBanner>{t("onboarding.demoFlow")}</DemoBanner>

              {resumeNotice && !completed ? (
                <Notice tone="info">
                  {t("onboarding.resumed", { seen: progress.seenCount, total: progress.totalSteps })}
                </Notice>
              ) : null}
              {onboarding.legacyConsentInvalidated ? (
                <Notice tone="warn">{t("onboarding.legacy")}</Notice>
              ) : null}
              {!consent.valid && consent.reason === "recipientsChanged" ? (
                <Notice tone="warn">
                  {t("onboarding.recipientsChanged")}{" "}
                  <Button size="sm" variant="glass" onClick={() => goToStepIndex(1)}>
                    {t("onboarding.reviewDisclosure")}
                  </Button>
                </Notice>
              ) : null}

              <div className="gd-field-value">
                <div className="gd-task-row-top">
                  <div>
                    <div className="gd-field-label">
                      {t("onboarding.stepOf", { index: index + 1, total: ONBOARDING_STEPS.length })}
                    </div>
                    <div className="gd-field-content">
                      <strong>{stepTitle(ONBOARDING_STEPS[index].id)}</strong>
                      {ONBOARDING_STEPS[index].gate
                        ? ` · ${t("onboarding.requiredGate")}`
                        : ` · ${t("onboarding.optionalPage")}`}
                    </div>
                  </div>
                  <StatusPill tone={consent.valid ? "ok" : "bad"}>
                    {consent.valid
                      ? t("onboarding.recipientsCount", { count: consent.recipients.length })
                      : t("app.sessionsBlocked")}
                  </StatusPill>
                </div>
                <div style={{ marginTop: 8 }}>
                  <Progress
                    value={progress.seenCount}
                    max={progress.totalSteps}
                    aria-label={t("onboarding.progressAria")}
                  />
                </div>
              </div>

              <div className="gd-step-rail" role="tablist" aria-label={t("onboarding.stepsAria")}>
                {ONBOARDING_STEPS.map((step, idx) => {
                  const allowed = canGoToStep(onboarding, idx);
                  const isCurrent = idx === index;
                  const seen = onboarding.seen[step.id];
                  const title = stepTitle(step.id);
                  return (
                    <button
                      key={step.id}
                      type="button"
                      role="tab"
                      className={`gd-step-chip ${seen ? "gd-step-chip-seen" : ""}`}
                      aria-current={isCurrent ? "step" : undefined}
                      aria-selected={isCurrent}
                      disabled={!allowed}
                      title={!allowed ? t("onboarding.completeGateFirst") : title}
                      onClick={() => goToStepIndex(idx)}
                    >
                      <span>{idx + 1}</span>
                      <span>{title}</span>
                      {step.gate ? <LockIcon /> : null}
                      {seen ? <span className="gd-hint">{t("onboarding.seen")}</span> : null}
                    </button>
                  );
                })}
              </div>

              <div className="gd-preview-card" role="tabpanel" aria-label={stepTitle(ONBOARDING_STEPS[index].id)}>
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
                  {t("onboarding.back")}
                </Button>
                {nextIndex < ONBOARDING_STEPS.length ? (
                  <Button
                    size="sm"
                    variant="filled"
                    disabled={!canNext}
                    onClick={() => onOnboardingChange(nextStep(onboarding))}
                    data-testid="onboarding-next"
                  >
                    {t("onboarding.continue", { title: stepTitle(ONBOARDING_STEPS[nextIndex].id) })}
                  </Button>
                ) : (
                  <span className="gd-hint">
                    {t("onboarding.finishHint", {
                      status: canGoToStep(onboarding, index) ? t("onboarding.ready") : t("onboarding.blocked"),
                    })}
                  </span>
                )}
                {!canNext && blockingGate ? (
                  <span className="gd-hint">
                    {t("onboarding.lockedBy", { title: stepTitle(blockingGate.id) })}{" "}
                    {blockingGate.id === "consent" ? t("onboarding.lockedConsent") : t("onboarding.lockedPermissions")}
                  </span>
                ) : null}
              </div>

              <div className="gd-hint">{t("onboarding.gateHint")}</div>
            </div>
          )}
        </Card>
      </div>
    </div>
  );
}
