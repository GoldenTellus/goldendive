import { describe, expect, it } from "vitest";
import {
  ONBOARDING_STEPS,
  ONBOARDING_STEP_IDS,
  acknowledgeConsent,
  applyLocalModelDefaults,
  canComplete,
  canGoToStep,
  completeOnboarding,
  currentStepIndex,
  defaultOnboarding,
  evaluateConsent,
  goToStep,
  nextStep,
  onboardingProgress,
  previousStep,
  revokeConsent,
  sessionGate,
  setPermissionsReviewed,
  updateModelSelection,
  updateVoiceSettings,
} from "./onboarding";
import { ONBOARDING_STORAGE_KEY, loadOnboarding, saveOnboarding } from "./onboardingStore";
import { createMemoryStorage } from "./storage";
import { computeRecipients, DEFAULT_MODEL_SELECTION } from "./recipients";

function consented() {
  let state = defaultOnboarding();
  state = goToStep(state, 1); // welcome -> consent
  state = acknowledgeConsent(state, "2026-12-25T10:00:00.000Z");
  return state;
}

describe("7-step onboarding order and gates", () => {
  it("has the exact seven steps in order with consent and permissions as gates", () => {
    expect(ONBOARDING_STEP_IDS).toEqual([
      "welcome",
      "consent",
      "byok",
      "localModel",
      "permissions",
      "voice",
      "shortcuts",
    ]);
    expect(ONBOARDING_STEPS.filter((step) => step.gate).map((step) => step.id)).toEqual(["consent", "permissions"]);
  });

  it("cannot skip consent and blocks session/frames until explicit consent", () => {
    const fresh = defaultOnboarding();
    expect(sessionGate(fresh)).toEqual({ sessionAllowed: false, frameCaptureAllowed: false, reason: "missing" });
    expect(canGoToStep(fresh, 1)).toBe(true);
    expect(canGoToStep(fresh, 2)).toBe(false);
    expect(goToStep(fresh, 2)).toBe(fresh);
    const atConsent = nextStep(fresh);
    expect(atConsent.currentStep).toBe("consent");
    expect(canGoToStep(atConsent, 2)).toBe(false);
    expect(nextStep(atConsent)).toBe(atConsent);

    const signed = acknowledgeConsent(atConsent, "2026-12-25T10:00:00.000Z");
    expect(signed.consent).toMatchObject({ acknowledged: true, disclosureVersion: 1 });
    expect(signed.consent?.recipients).toEqual(["ark.cn-beijing.volces.com", "dashscope.aliyuncs.com"]);
    expect(sessionGate(signed)).toMatchObject({ sessionAllowed: true, frameCaptureAllowed: true });
    expect(nextStep(signed).currentStep).toBe("byok");
  });
});

describe("recipient computation and re-consent", () => {
  it("unions planner/live/stt/decider/key external hosts and excludes local/loopback", () => {
    expect(computeRecipients(DEFAULT_MODEL_SELECTION)).toEqual([
      "ark.cn-beijing.volces.com",
      "dashscope.aliyuncs.com",
    ]);
    const localOnly = applyLocalModelDefaults(defaultOnboarding());
    expect(computeRecipients(localOnly.model)).toEqual([]);
    const allLocal = computeRecipients({
      planner: "local-ollama",
      live: "off",
      stt: "local-whisper",
      decider: "local",
      key: "keychain",
    });
    expect(allLocal).toEqual([]);
  });

  it("invalidates consent when recipients change and requires re-consent", () => {
    let state = consented();
    expect(evaluateConsent(state).valid).toBe(true);
    state = updateModelSelection(state, { ...state.model, planner: "openai" });
    const consent = evaluateConsent(state);
    expect(consent.valid).toBe(false);
    expect(consent.reason).toBe("recipientsChanged");
    expect(consent.recipients).toEqual(["api.openai.com", "ark.cn-beijing.volces.com"]);
    expect(sessionGate(state).sessionAllowed).toBe(false);
    expect(canGoToStep(state, 3)).toBe(false);
    expect(canComplete(state).ok).toBe(false);

    state = acknowledgeConsent(state, "2026-12-25T10:05:00.000Z");
    expect(evaluateConsent(state).valid).toBe(true);
    expect(sessionGate(state).sessionAllowed).toBe(true);
  });

  it("revoking consent blocks session/frames again", () => {
    let state = consented();
    state = revokeConsent(state);
    expect(state.consent).toBeNull();
    expect(sessionGate(state).sessionAllowed).toBe(false);
  });
});

describe("permissions gate and completion", () => {
  it("requires permissions review and all gates seen to complete", () => {
    let state = consented();
    expect(canGoToStep(state, 4)).toBe(true);
    expect(canGoToStep(state, 5)).toBe(false);
    state = goToStep(state, 4);
    expect(state.currentStep).toBe("permissions");
    expect(canGoToStep(state, 5)).toBe(false);
    expect(nextStep(state).currentStep).toBe("permissions");
    const failed = completeOnboarding(state);
    expect(failed.completed).toBe(false);
    expect(failed.reasons.join(" ")).toContain("Permissions");

    state = setPermissionsReviewed(state, true);
    expect(canGoToStep(state, 5)).toBe(true);
    state = goToStep(state, 5);
    expect(state.currentStep).toBe("voice");
    state = goToStep(state, 6);
    expect(state.currentStep).toBe("shortcuts");
    const done = completeOnboarding(state, "2026-12-25T10:10:00.000Z");
    expect(done.completed).toBe(true);
    expect(done.state.completedAt).toBe("2026-12-25T10:10:00.000Z");
    expect(onboardingProgress(done.state).completed).toBe(true);
  });

  it("clears completion if model recipients change after finishing", () => {
    let state = consented();
    state = setPermissionsReviewed(state, true);
    state = goToStep(state, 6);
    state = completeOnboarding(state).state;
    expect(state.completedAt).not.toBeNull();
    state = updateModelSelection(state, { ...state.model, planner: "local-ollama" });
    expect(state.completedAt).toBeNull();
    expect(canComplete(state).ok).toBe(false);
  });

  it("persists progress on every page and restores consent across restart", () => {
    const storage = createMemoryStorage();
    let state = defaultOnboarding();
    state = nextStep(state);
    saveOnboarding(state, storage);
    let loaded = loadOnboarding(storage);
    expect(loaded.state.currentStep).toBe("consent");
    expect(loaded.state.consent).toBeNull();
    expect(sessionGate(loaded.state).sessionAllowed).toBe(false);

    state = acknowledgeConsent(state, "2026-12-25T10:00:00.000Z");
    saveOnboarding(state, storage);
    loaded = loadOnboarding(storage);
    expect(loaded.restored).toBe(true);
    expect(loaded.state.currentStep).toBe("consent");
    expect(evaluateConsent(loaded.state).valid).toBe(true);
    expect(sessionGate(loaded.state).sessionAllowed).toBe(true);
    expect(storage.getItem(ONBOARDING_STORAGE_KEY)).toContain("acknowledged");
  });

  it("restart never implies consent and clamps past gates", () => {
    const storage = createMemoryStorage();
    storage.setItem(
      ONBOARDING_STORAGE_KEY,
      JSON.stringify({
        schemaVersion: 1,
        currentStep: "shortcuts",
        seen: { welcome: true, consent: true, byok: true, localModel: true, permissions: true, voice: true, shortcuts: true },
        consent: null,
        model: DEFAULT_MODEL_SELECTION,
        permissionsReviewed: true,
        completedAt: "2026-12-25T10:10:00.000Z",
      }),
    );
    const loaded = loadOnboarding(storage);
    expect(loaded.state.currentStep).toBe("consent");
    expect(loaded.state.consent).toBeNull();
    expect(loaded.state.completedAt).toBeNull();
    expect(sessionGate(loaded.state).sessionAllowed).toBe(false);
  });

  it("invalidates legacy stored consent and asks for re-consent", () => {
    const storage = createMemoryStorage();
    storage.setItem(
      ONBOARDING_STORAGE_KEY,
      JSON.stringify({ consentAccepted: true, recipients: ["api.openai.com"], currentStep: "shortcuts" }),
    );
    const loaded = loadOnboarding(storage);
    expect(loaded.legacyConsentInvalidated).toBe(true);
    expect(loaded.state.legacyConsentInvalidated).toBe(true);
    expect(loaded.state.consent).toBeNull();
    expect(loaded.state.currentStep).toBe("welcome");
    expect(sessionGate(loaded.state).sessionAllowed).toBe(false);

    const reconsented = acknowledgeConsent(loaded.state, "2026-12-25T10:00:00.000Z");
    expect(reconsented.legacyConsentInvalidated).toBe(false);
    expect(evaluateConsent(reconsented).valid).toBe(true);
  });

  it("sanitizes voice settings and supports back navigation", () => {
    let state = consented();
    state = updateVoiceSettings(state, { key: "fn", pauseSeconds: 99 });
    expect(state.voice).toEqual({ key: "fn", pauseSeconds: 4 });
    state = previousStep(state);
    expect(currentStepIndex(state)).toBe(0);
    expect(previousStep(state).currentStep).toBe("welcome");
  });
});
