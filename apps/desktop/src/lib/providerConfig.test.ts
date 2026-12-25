import { describe, expect, it } from "vitest";
import {
  MOCK_PROVIDER_CONFIG_DETAIL,
  PROVIDER_CONFIG_NOTE,
  createMockProviderConfigView,
  draftToProviderConfigInput,
  emptyProviderDraft,
  keyPresenceForDraft,
  providerConfigToDraft,
  providerConfigUnavailable,
  providerDraftEquals,
  type ProviderConfigView,
} from "./providerConfig";

function savedView(overrides: Partial<ProviderConfigView> = {}): ProviderConfigView {
  return {
    path: "/Users/alice/.config/goldendive/config.json",
    exists: true,
    state: "ok",
    providers: [
      {
        name: "openai",
        baseUrl: "https://api.openai.com/v1",
        model: "gpt-4.1-mini",
        apiKeyEnv: "OPENAI_API_KEY",
        keyPresent: true,
        convention: "norm1000",
        stream: true,
        live: false,
      },
      {
        name: "local",
        baseUrl: "http://127.0.0.1:11434/v1",
        model: "llama",
        apiKeyEnv: "LOCAL_KEY",
        keyPresent: false,
        convention: "",
        stream: true,
        live: false,
      },
    ],
    selectedProvider: "openai",
    error: null,
    note: PROVIDER_CONFIG_NOTE,
    simulated: false,
    ...overrides,
  };
}

describe("provider config draft helpers", () => {
  it("maps saved providers to editable drafts without exposing keys", () => {
    const view = savedView();
    const draft = providerConfigToDraft(view);
    expect(draft.provider).toBe("openai");
    expect(draft.providers).toHaveLength(2);
    expect(draft.providers[0]).toEqual({
      name: "openai",
      baseUrl: "https://api.openai.com/v1",
      model: "gpt-4.1-mini",
      apiKeyEnv: "OPENAI_API_KEY",
    });
    expect(JSON.stringify(draft)).not.toContain("sk-");
  });

  it("builds bounded input with env names only and trims/empty normalization", () => {
    const input = draftToProviderConfigInput(
      [
        {
          name: " openai ",
          baseUrl: " https://api.openai.com/v1 ",
          model: " gpt ",
          apiKeyEnv: " OPENAI_API_KEY ",
        },
        { name: "local", baseUrl: "http://127.0.0.1/v1", model: "m", apiKeyEnv: "   " },
      ],
      " openai ",
    );
    expect(input).toEqual({
      providers: [
        {
          name: "openai",
          baseUrl: "https://api.openai.com/v1",
          model: "gpt",
          apiKeyEnv: "OPENAI_API_KEY",
        },
        {
          name: "local",
          baseUrl: "http://127.0.0.1/v1",
          model: "m",
          apiKeyEnv: null,
        },
      ],
      provider: "openai",
    });
    expect(Object.keys(input.providers[0])).toEqual(["name", "baseUrl", "model", "apiKeyEnv"]);
    expect(input.provider).toBe("openai");
    expect(
      draftToProviderConfigInput([{ ...emptyProviderDraft(), name: "p", model: "m" }], "")
        .provider,
    ).toBeNull();
  });

  it("tracks dirty state against the loaded view", () => {
    const view = savedView();
    const base = providerConfigToDraft(view);
    expect(providerDraftEquals(base.providers, base.provider, view)).toBe(true);
    const changed = [{ ...base.providers[0], model: "other" }, base.providers[1]];
    expect(providerDraftEquals(changed, base.provider, view)).toBe(false);
    expect(providerDraftEquals(base.providers, "local", view)).toBe(false);
  });

  it("reports env presence from saved view only", () => {
    const view = savedView();
    expect(
      keyPresenceForDraft(view, { name: "openai", baseUrl: "", model: "", apiKeyEnv: "OPENAI_API_KEY" }),
    ).toBe("present");
    expect(
      keyPresenceForDraft(view, { name: "local", baseUrl: "", model: "", apiKeyEnv: "LOCAL_KEY" }),
    ).toBe("missing");
    expect(
      keyPresenceForDraft(view, { name: "new", baseUrl: "", model: "", apiKeyEnv: "NEW_KEY" }),
    ).toBe("unknown");
    const noEnv = savedView({
      providers: [{ ...view.providers[0], apiKeyEnv: null, keyPresent: false }],
    });
    expect(
      keyPresenceForDraft(noEnv, { name: "openai", baseUrl: "", model: "", apiKeyEnv: "" }),
    ).toBe("unknown");
  });

  it("mock and unavailable views are clearly labelled and never ok", () => {
    const mock = createMockProviderConfigView();
    expect(mock.state).toBe("mock");
    expect(mock.simulated).toBe(true);
    expect(mock.exists).toBe(false);
    expect(mock.providers).toHaveLength(0);
    expect(mock.note).toContain(MOCK_PROVIDER_CONFIG_DETAIL);
    const unavailable = providerConfigUnavailable("broken", "ipc_error", "provider_config_save");
    expect(unavailable.state).toBe("unavailable");
    expect(unavailable.simulated).toBe(false);
    expect(unavailable.error).toContain("provider_config_save command failed: broken");
  });
});
