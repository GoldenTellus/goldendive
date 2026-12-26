// Consent gate, recipient coverage and onboarding setting updates.

import {
  LOCAL_MODEL_SELECTION,
  computeRecipients,
  sanitizeModelSelection,
  type ModelSelection,
} from "./recipients";
import { sanitizeVoiceSettings, type VoiceSettings } from "./voice";
import {
  DISCLOSURE_VERSION,
  type OnboardingState,
  type StoredConsent,
} from "./onboardingTypes";

export type ConsentValidityReason = "valid" | "missing" | "incomplete" | "staleVersion" | "recipientsChanged";

export interface ConsentValidity {
  valid: boolean;
  reason: ConsentValidityReason;
  recipients: string[];
  storedRecipients: string[] | null;
}

function sameSet(a: string[], b: string[]): boolean {
  if (a.length !== b.length) return false;
  return a.every((value, index) => value === b[index]);
}

function sorted(values: string[]): string[] {
  return [...new Set(values.map((value) => value.trim().toLowerCase()).filter(Boolean))].sort();
}

export function evaluateConsent(state: OnboardingState): ConsentValidity {
  const recipients = computeRecipients(state.model);
  const consent = state.consent;
  if (!consent || consent.acknowledged !== true || !Array.isArray(consent.recipients)) {
    return { valid: false, reason: "missing", recipients, storedRecipients: null };
  }
  const storedRecipients = sorted(consent.recipients);
  if (consent.disclosureVersion !== DISCLOSURE_VERSION) {
    return { valid: false, reason: "staleVersion", recipients, storedRecipients };
  }
  if (!sameSet(recipients, storedRecipients)) {
    return { valid: false, reason: "recipientsChanged", recipients, storedRecipients };
  }
  return { valid: true, reason: "valid", recipients, storedRecipients };
}

/** Explicit consent for currently computed recipients; does not cover later recipient changes. */
export function acknowledgeConsent(
  state: OnboardingState,
  nowIso: string = new Date().toISOString(),
): OnboardingState {
  const recipients = computeRecipients(state.model);
  return {
    ...state,
    consent: {
      acknowledged: true,
      recipients,
      disclosureVersion: DISCLOSURE_VERSION,
      agreedAt: nowIso,
    },
    seen: { ...state.seen, consent: true },
    legacyConsentInvalidated: false,
  };
}

export function revokeConsent(state: OnboardingState): OnboardingState {
  return {
    ...state,
    consent: null,
    completedAt: null,
    seen: { ...state.seen, consent: false },
  };
}

function reconcileCompletion(state: OnboardingState): OnboardingState {
  const consent = evaluateConsent(state);
  if (!consent.valid || !state.permissionsReviewed) {
    return { ...state, completedAt: null };
  }
  return state;
}

export function updateModelSelection(state: OnboardingState, model: ModelSelection): OnboardingState {
  return reconcileCompletion({ ...state, model: sanitizeModelSelection(model) });
}

export function applyLocalModelDefaults(state: OnboardingState): OnboardingState {
  return updateModelSelection(state, LOCAL_MODEL_SELECTION);
}

export function setPermissionsReviewed(state: OnboardingState, reviewed: boolean): OnboardingState {
  return reconcileCompletion({
    ...state,
    permissionsReviewed: reviewed,
    seen: { ...state.seen, permissions: reviewed },
    completedAt: reviewed ? state.completedAt : null,
  });
}

export function updateVoiceSettings(state: OnboardingState, voice: VoiceSettings): OnboardingState {
  return { ...state, voice: sanitizeVoiceSettings(voice) };
}

export interface SessionGate {
  sessionAllowed: boolean;
  frameCaptureAllowed: boolean;
  reason: ConsentValidityReason;
}

/** Before consent there is no session and no frame capture (UI gate + Rust SessionService/VoiceService consent gate). */
export function sessionGate(state: OnboardingState): SessionGate {
  const consent = evaluateConsent(state);
  return {
    sessionAllowed: consent.valid,
    frameCaptureAllowed: consent.valid,
    reason: consent.reason,
  };
}

export function sanitizeStoredConsent(raw: unknown): StoredConsent | null {
  if (!raw || typeof raw !== "object") return null;
  const record = raw as Record<string, unknown>;
  if (
    record.acknowledged !== true ||
    !Array.isArray(record.recipients) ||
    typeof record.disclosureVersion !== "number"
  ) {
    return null;
  }
  return {
    acknowledged: true,
    recipients: sorted(record.recipients.filter((value): value is string => typeof value === "string")),
    disclosureVersion: record.disclosureVersion,
    agreedAt: typeof record.agreedAt === "string" ? record.agreedAt : "",
  };
}
