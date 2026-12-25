// Persistence + legacy consent migration for onboarding.

import { StorageLike, readJson, writeJson } from "./storage";
import { OnboardingState, sanitizeOnboarding } from "./onboarding";

export const ONBOARDING_STORAGE_KEY = "goldendive.onboarding.v1";

export interface LoadedOnboarding {
  state: OnboardingState;
  restored: boolean;
  legacyConsentInvalidated: boolean;
}

export function loadOnboarding(storage: StorageLike | null): LoadedOnboarding {
  const raw = readJson(storage, ONBOARDING_STORAGE_KEY);
  if (!raw || typeof raw !== "object") {
    return { state: sanitizeOnboarding(null), restored: false, legacyConsentInvalidated: false };
  }
  const record = raw as Record<string, unknown>;
  if (record.schemaVersion !== 1) {
    // Old/unknown stored formats are not trusted. If they claimed consent, surface a re-consent notice.
    const legacyConsent =
      Boolean(record.consentAccepted) ||
      Boolean(record.consented) ||
      Boolean(record.consent) ||
      Array.isArray(record.recipients);
    const state = sanitizeOnboarding(null, legacyConsent);
    return { state, restored: false, legacyConsentInvalidated: legacyConsent };
  }
  const state = sanitizeOnboarding(record, false);
  return { state, restored: true, legacyConsentInvalidated: state.legacyConsentInvalidated };
}

export function saveOnboarding(state: OnboardingState, storage: StorageLike | null): boolean {
  return writeJson(storage, ONBOARDING_STORAGE_KEY, state);
}
