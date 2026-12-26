// Backend-persisted first-use disclosure consent DTOs and honest fallbacks.

import { DISCLOSURE_VERSION } from "./onboardingTypes";

export const MOCK_CONSENT_DETAIL =
  "Web preview mock: backend consent persistence (consent_record/consent_revoke) requires the Tauri desktop runtime. Local onboarding state is still a preview only.";

export interface ConsentStatusView {
  path: string;
  recorded: boolean;
  valid: boolean;
  /** ok | missing | invalid | stale_version | unavailable | mock */
  state: string;
  disclosureVersion: number;
  recipients: string[];
  agreedAtMs?: number | null;
  error?: string | null;
}

export function consentStatusUnavailable(
  message: string,
  code = "ipc_error",
  command = "consent_status",
): ConsentStatusView {
  return {
    path: "",
    recorded: false,
    valid: false,
    state: code,
    disclosureVersion: DISCLOSURE_VERSION,
    recipients: [],
    agreedAtMs: null,
    error: `${command} command failed: ${message}`,
  };
}

/** True when local onboarding says consent is valid but the Tauri backend disagrees. */
export function backendConsentMismatch(
  localValid: boolean,
  hasLocalConsent: boolean,
  backend: ConsentStatusView | null,
): boolean {
  return (
    backend !== null &&
    backend.state !== "mock" &&
    hasLocalConsent &&
    localValid &&
    !backend.valid
  );
}
