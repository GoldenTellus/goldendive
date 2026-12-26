import { describe, expect, it } from "vitest";
import { createTauriBridge, TAURI_COMMANDS } from "./bridge";
import { backendConsentMismatch, type ConsentStatusView } from "./consent";

const recorded: ConsentStatusView = {
  path: "/tmp/consent.json",
  recorded: true,
  valid: true,
  state: "ok",
  disclosureVersion: 1,
  recipients: ["api.openai.com"],
  agreedAtMs: 1700000000000,
  error: null,
};

describe("consent bridge", () => {
  it("maps consent commands and camelCase args, returning live payloads unchanged", async () => {
    const calls: { command: string; args?: Record<string, unknown> }[] = [];
    const bridge = createTauriBridge(async <T,>(command: string, args?: Record<string, unknown>) => {
      calls.push({ command, args });
      if (command === "consent_record") return recorded as T;
      if (command === "consent_revoke") return { ...recorded, recorded: false, valid: false, state: "missing", recipients: [], agreedAtMs: null } as T;
      return recorded as T;
    });

    const status = await bridge.getConsentStatus();
    expect(status.source).toBe("tauri");
    expect(status.data).toEqual(recorded);

    const result = await bridge.recordConsent(["api.openai.com", "dashscope.aliyuncs.com"], 1);
    expect(result.error).toBeUndefined();
    expect(result.data).toEqual(recorded);

    const revoked = await bridge.revokeConsent();
    expect(revoked.data.state).toBe("missing");

    expect(calls).toEqual([
      { command: "consent_status", args: undefined },
      {
        command: "consent_record",
        args: { recipients: ["api.openai.com", "dashscope.aliyuncs.com"], disclosureVersion: 1 },
      },
      { command: "consent_revoke", args: undefined },
    ]);
    expect(TAURI_COMMANDS).toContain("consent_status");
    expect(TAURI_COMMANDS).toContain("consent_record");
    expect(TAURI_COMMANDS).toContain("consent_revoke");
  });

  it("surfaces structured Tauri consent errors without faking success", async () => {
    const bridge = createTauriBridge(async () => {
      throw { status: 403, code: "consent_required", message: "consent required" };
    });
    const result = await bridge.recordConsent(["api.openai.com"], 1);
    expect(result.source).toBe("tauri");
    expect(result.data.valid).toBe(false);
    expect(result.error).toContain("consent_record failed");
    expect(result.errorCode).toBe("consent_required");
    expect(result.errorStatus).toBe(403);
  });
});

describe("consent reconciliation helper", () => {
  it("flags local-valid/backend-invalid mismatches but not preview mock or invalid local state", () => {
    const invalid = { ...recorded, valid: false, state: "missing" };
    const mock = { ...recorded, valid: false, state: "mock" };
    expect(backendConsentMismatch(true, true, invalid)).toBe(true);
    expect(backendConsentMismatch(true, true, mock)).toBe(false);
    expect(backendConsentMismatch(true, false, invalid)).toBe(false);
    expect(backendConsentMismatch(false, true, invalid)).toBe(false);
    expect(backendConsentMismatch(true, true, recorded)).toBe(false);
  });
});
