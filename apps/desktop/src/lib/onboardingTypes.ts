// Onboarding 7-step flow: shared types, steps and defaults (ADR-0001 §行为不变量 9–10).

import { DEFAULT_MODEL_SELECTION, type ModelSelection } from "./recipients";
import { DEFAULT_VOICE_SETTINGS, type VoiceSettings } from "./voice";

export type OnboardingStepId =
  | "welcome"
  | "consent"
  | "byok"
  | "localModel"
  | "permissions"
  | "voice"
  | "shortcuts";

export interface OnboardingStepDef {
  id: OnboardingStepId;
  title: string;
  gate: boolean;
}

export const ONBOARDING_STEPS: readonly OnboardingStepDef[] = [
  { id: "welcome", title: "Welcome", gate: false },
  { id: "consent", title: "First disclosure & recipient consent", gate: true },
  { id: "byok", title: "BYOK model", gate: false },
  { id: "localModel", title: "Local model", gate: false },
  { id: "permissions", title: "Permissions (4 + driver extension)", gate: true },
  { id: "voice", title: "Voice", gate: false },
  { id: "shortcuts", title: "Shortcuts", gate: false },
];

export const ONBOARDING_STEP_IDS: readonly OnboardingStepId[] = ONBOARDING_STEPS.map((step) => step.id);
export const DISCLOSURE_VERSION = 1;

export interface StoredConsent {
  acknowledged: true;
  recipients: string[];
  disclosureVersion: number;
  agreedAt: string;
}

export interface OnboardingState {
  schemaVersion: 1;
  currentStep: OnboardingStepId;
  seen: Record<OnboardingStepId, boolean>;
  consent: StoredConsent | null;
  model: ModelSelection;
  voice: VoiceSettings;
  permissionsReviewed: boolean;
  completedAt: string | null;
  legacyConsentInvalidated: boolean;
}

export function emptySeen(): Record<OnboardingStepId, boolean> {
  return {
    welcome: false,
    consent: false,
    byok: false,
    localModel: false,
    permissions: false,
    voice: false,
    shortcuts: false,
  };
}

export function defaultOnboarding(): OnboardingState {
  return {
    schemaVersion: 1,
    currentStep: "welcome",
    seen: emptySeen(),
    consent: null,
    model: { ...DEFAULT_MODEL_SELECTION },
    voice: { ...DEFAULT_VOICE_SETTINGS },
    permissionsReviewed: false,
    completedAt: null,
    legacyConsentInvalidated: false,
  };
}

export function stepIndex(stepId: OnboardingStepId): number {
  return ONBOARDING_STEP_IDS.indexOf(stepId);
}
