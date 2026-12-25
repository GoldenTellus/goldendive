// Onboarding navigation, gates, completion and restart sanitization.

import {
  ONBOARDING_STEPS,
  ONBOARDING_STEP_IDS,
  defaultOnboarding,
  emptySeen,
  stepIndex,
  type OnboardingState,
  type OnboardingStepId,
} from "./onboardingTypes";
import { evaluateConsent, sanitizeStoredConsent } from "./onboardingConsent";
import { sanitizeModelSelection } from "./recipients";
import { sanitizeVoiceSettings } from "./voice";

export function currentStepIndex(state: OnboardingState): number {
  return stepIndex(state.currentStep);
}

export function isStepGateSatisfied(state: OnboardingState, stepId: OnboardingStepId): boolean {
  if (stepId === "consent") return evaluateConsent(state).valid && state.seen.consent;
  if (stepId === "permissions") return state.permissionsReviewed && state.seen.permissions;
  return true;
}

export function canGoToStep(state: OnboardingState, targetIndex: number): boolean {
  if (!Number.isInteger(targetIndex) || targetIndex < 0 || targetIndex >= ONBOARDING_STEPS.length) return false;
  if (targetIndex <= currentStepIndex(state)) return true;
  for (let i = 0; i < targetIndex; i += 1) {
    const step = ONBOARDING_STEPS[i];
    if (step.gate && !isStepGateSatisfied(state, step.id)) return false;
  }
  return true;
}

export function goToStep(state: OnboardingState, targetIndex: number): OnboardingState {
  if (!canGoToStep(state, targetIndex)) return state;
  const currentIndex = currentStepIndex(state);
  if (targetIndex === currentIndex) return state;
  const nextStep = ONBOARDING_STEPS[targetIndex].id;
  const seen = { ...state.seen };
  if (targetIndex > currentIndex) seen[state.currentStep] = true;
  return { ...state, currentStep: nextStep, seen };
}

export function nextStep(state: OnboardingState): OnboardingState {
  return goToStep(state, currentStepIndex(state) + 1);
}

export function previousStep(state: OnboardingState): OnboardingState {
  return goToStep(state, currentStepIndex(state) - 1);
}

export interface CompletionCheck {
  ok: boolean;
  reasons: string[];
}

export function canComplete(state: OnboardingState): CompletionCheck {
  const reasons: string[] = [];
  const consent = evaluateConsent(state);
  if (!consent.valid) reasons.push(`Consent is not valid (${consent.reason})`);
  if (!state.seen.consent) reasons.push("Disclosure step has not been seen");
  if (!state.permissionsReviewed || !state.seen.permissions) reasons.push("Permissions gate has not been reviewed");
  return { ok: reasons.length === 0, reasons };
}

export function completeOnboarding(
  state: OnboardingState,
  nowIso: string = new Date().toISOString(),
): { state: OnboardingState; completed: boolean; reasons: string[] } {
  const check = canComplete(state);
  if (!check.ok) return { state, completed: false, reasons: check.reasons };
  return { state: { ...state, completedAt: nowIso, currentStep: "shortcuts" }, completed: true, reasons: [] };
}

export function onboardingProgress(state: OnboardingState): {
  seenCount: number;
  totalSteps: number;
  completed: boolean;
  resumeNeeded: boolean;
} {
  const seenCount = ONBOARDING_STEPS.filter(
    (step) => state.seen[step.id] || (step.gate && isStepGateSatisfied(state, step.id)),
  ).length;
  return {
    seenCount,
    totalSteps: ONBOARDING_STEPS.length,
    completed: state.completedAt !== null && canComplete(state).ok,
    resumeNeeded: currentStepIndex(state) > 0 || Object.values(state.seen).some(Boolean),
  };
}

export function sanitizeOnboarding(raw: unknown, legacyConsent?: boolean): OnboardingState {
  const base = defaultOnboarding();
  if (!raw || typeof raw !== "object") return { ...base, legacyConsentInvalidated: Boolean(legacyConsent) };
  const record = raw as Record<string, unknown>;
  const model = sanitizeModelSelection(record.model);
  const voice = sanitizeVoiceSettings(record.voice);
  const step =
    typeof record.currentStep === "string" && (ONBOARDING_STEP_IDS as readonly string[]).includes(record.currentStep)
      ? (record.currentStep as OnboardingStepId)
      : "welcome";
  const seen = { ...emptySeen() };
  if (record.seen && typeof record.seen === "object") {
    ONBOARDING_STEP_IDS.forEach((id) => {
      seen[id] = Boolean((record.seen as Record<string, unknown>)[id]);
    });
  }
  const state: OnboardingState = {
    ...base,
    currentStep: step,
    seen,
    consent: sanitizeStoredConsent(record.consent),
    model,
    voice,
    permissionsReviewed: Boolean(record.permissionsReviewed),
    completedAt: typeof record.completedAt === "string" ? record.completedAt : null,
    legacyConsentInvalidated: Boolean(legacyConsent),
  };
  return sanitizeProgress(state);
}

/** Restart recovery never implies consent; clamp past unsatisfied gates and drop invalid completion. */
export function sanitizeProgress(state: OnboardingState): OnboardingState {
  let next: OnboardingState = { ...state, seen: { ...state.seen }, voice: sanitizeVoiceSettings(state.voice) };
  const consent = evaluateConsent(next);
  if (!consent.valid) {
    if (currentStepIndex(next) > stepIndex("consent")) next = { ...next, currentStep: "consent" };
    next = { ...next, completedAt: null, seen: { ...next.seen, consent: false } };
  } else if (!next.seen.consent) {
    next = { ...next, seen: { ...next.seen, consent: true } };
  }
  if (next.permissionsReviewed) {
    next = { ...next, seen: { ...next.seen, permissions: true } };
  } else if (currentStepIndex(next) > stepIndex("permissions")) {
    next = { ...next, currentStep: "permissions", completedAt: null };
  }
  if (!canComplete(next).ok) next = { ...next, completedAt: null };
  return next;
}
