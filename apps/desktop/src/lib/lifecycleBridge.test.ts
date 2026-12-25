import { describe, expect, it } from "vitest";
import {
  TAURI_COMMANDS,
  createTauriBridge,
  type HelperLifecycleStatus,
  type ProviderConfigInput,
  type ProviderConfigView,
  type TauriInvoke,
} from "./bridge";
import { createMockBackendData, mockBridge } from "./bridgeMock";
import { HELPER_TCC_NOTE } from "./helperLifecycle";
import { createMockProviderConfigView, PROVIDER_CONFIG_NOTE } from "./providerConfig";

function lifecycleFixture(overrides: Partial<HelperLifecycleStatus> = {}): HelperLifecycleStatus {
  return {
    state: "running",
    ok: true,
    code: "started",
    detail: "helper started",
    simulated: false,
    liveProbe: true,
    ownedByApp: true,
    running: true,
    socketPath: "/tmp/native.sock",
    pid: 4242,
    startedAtMs: 100,
    tokenInMemory: true,
    authRequired: true,
    helperVersion: "0.1.0",
    health: createMockBackendData().helper,
    preflight: {
      binaryPath: "/tmp/goldendive",
      binaryExists: true,
      binaryExecutable: true,
      tccProbed: true,
      tccNote: HELPER_TCC_NOTE,
      accessibility: true,
      screenRecording: null,
      inputMonitoring: false,
      issues: [],
    },
    outputTail: null,
    lastError: null,
    ...overrides,
  };
}

function providerViewFixture(overrides: Partial<ProviderConfigView> = {}): ProviderConfigView {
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

describe("Tauri helper lifecycle bridge mapping", () => {
  it("maps helper_status/start/stop and provider config commands to Tauri args", async () => {
    const calls: Array<{ command: string; args?: Record<string, unknown> }> = [];
    const lifecycle = lifecycleFixture();
    const provider = providerViewFixture();
    const invoke: TauriInvoke = async <T,>(
      command: string,
      args?: Record<string, unknown>,
    ): Promise<T> => {
      calls.push({ command, args });
      if (command === "helper_status") return lifecycle as T;
      if (command === "helper_start") return { ...lifecycle, code: "started" } as T;
      if (command === "helper_stop") return { ...lifecycle, state: "stopped", code: "stopped" } as T;
      if (command === "provider_config_get") return provider as T;
      if (command === "provider_config_save") return provider as T;
      throw new Error(`unexpected ${command}`);
    };
    const bridge = createTauriBridge(invoke);

    const status = await bridge.getHelperStatus();
    expect(status.source).toBe("tauri");
    expect(status.error).toBeUndefined();
    expect(status.data.state).toBe("running");
    expect(status.data.tokenInMemory).toBe(true);

    const startedNoArg = await bridge.startHelper();
    expect(startedNoArg.data.ok).toBe(true);
    const startedArg = await bridge.startHelper("/tmp/custom.sock");
    expect(startedArg.data.code).toBe("started");
    const stopped = await bridge.stopHelper();
    expect(stopped.data.state).toBe("stopped");

    const loaded = await bridge.getProviderConfig();
    expect(loaded.source).toBe("tauri");
    expect(loaded.data.providers[0].keyPresent).toBe(true);
    const input: ProviderConfigInput = {
      providers: [
        {
          name: "openai",
          baseUrl: "https://api.openai.com/v1",
          model: "gpt-4.1-mini",
          apiKeyEnv: "OPENAI_API_KEY",
        },
      ],
      provider: "openai",
    };
    const saved = await bridge.saveProviderConfig(input);
    expect(saved.data.state).toBe("ok");

    expect(calls).toEqual([
      { command: "helper_status", args: undefined },
      { command: "helper_start", args: undefined },
      { command: "helper_start", args: { socketPath: "/tmp/custom.sock" } },
      { command: "helper_stop", args: undefined },
      { command: "provider_config_get", args: undefined },
      { command: "provider_config_save", args: { input } },
    ]);
  });

  it("returns structured unavailable lifecycle data on IPC rejection instead of mock success", async () => {
    const bridge = createTauriBridge(async () => {
      throw new Error("ipc failed");
    });
    for (const [action, command] of [
      [() => bridge.getHelperStatus(), "helper_status"],
      [() => bridge.startHelper(), "helper_start"],
      [() => bridge.stopHelper(), "helper_stop"],
    ] as const) {
      const result = await action();
      expect(result.source).toBe("tauri");
      expect(result.error).toContain(`${command} failed`);
      expect(result.errorCode).toBe("ipc_error");
      expect(result.data.state).toBe("error");
      expect(result.data.ok).toBe(false);
      expect(result.data.code).toBe("ipc_error");
      expect(result.data.simulated).toBe(false);
      expect(result.data.liveProbe).toBe(false);
      expect(result.data.running).toBe(false);
      expect(result.data.ownedByApp).toBe(false);
      expect(result.data.tokenInMemory).toBe(false);
    }

    const provider = await bridge.getProviderConfig();
    expect(provider.source).toBe("tauri");
    expect(provider.error).toContain("provider_config_get failed");
    expect(provider.data.simulated).toBe(false);
    expect(provider.data.state).toBe("unavailable");
    expect(provider.data.providers).toEqual([]);
    const save = await bridge.saveProviderConfig({ providers: [], provider: null });
    expect(save.error).toContain("provider_config_save failed");
    expect(save.data.error).toContain("provider_config_save command failed");
  });

  it("preserves structured validation error codes/status from provider_config_save", async () => {
    const bridge = createTauriBridge(async () => {
      throw {
        status: 400,
        code: "invalid_api_key_env",
        message: "api_key_env must be an environment variable name, not a secret value",
      };
    });
    const result = await bridge.saveProviderConfig({
      providers: [
        {
          name: "p",
          baseUrl: "https://example.test/v1",
          model: "m",
          apiKeyEnv: "sk-not-allowed",
        },
      ],
      provider: "p",
    });
    expect(result.source).toBe("tauri");
    expect(result.errorCode).toBe("invalid_api_key_env");
    expect(result.errorStatus).toBe(400);
    expect(result.error).toContain("environment variable name");
    expect(result.data.simulated).toBe(false);
    expect(result.data.state).toBe("unavailable");
  });

  it("preserves an honest non-ok helper action status (e.g. auth_required)", async () => {
    const authRequired = lifecycleFixture({
      state: "auth_required",
      ok: false,
      code: "auth_failed",
      detail: "external helper requires GOLDENDIVE_HELPER_TOKEN",
      ownedByApp: false,
      running: true,
      tokenInMemory: false,
    });
    const bridge = createTauriBridge(async <T,>() => authRequired as T);
    const result = await bridge.startHelper();
    expect(result.source).toBe("tauri");
    expect(result.error).toBeUndefined();
    expect(result.data.ok).toBe(false);
    expect(result.data.state).toBe("auth_required");
    expect(result.data.code).toBe("auth_failed");
    expect(result.data.ownedByApp).toBe(false);
  });
});

describe("mock bridge lifecycle/provider honesty", () => {
  it("never claims helper start/stop or config save succeeded in web preview", async () => {
    expect(TAURI_COMMANDS).toContain("helper_start");
    expect(TAURI_COMMANDS).toContain("provider_config_save");
    const status = await mockBridge.getHelperStatus();
    expect(status.source).toBe("mock");
    expect(status.data.simulated).toBe(true);
    expect(status.data.state).toBe("mock");
    expect(status.data.running).toBe(false);
    const start = await mockBridge.startHelper();
    expect(start.source).toBe("mock");
    expect(start.error).toContain("Web preview");
    expect(start.data.simulated).toBe(true);
    expect(start.data.running).toBe(false);
    const stop = await mockBridge.stopHelper();
    expect(stop.error).toContain("Web preview");
    expect(stop.data.state).toBe("mock");
    const config = await mockBridge.getProviderConfig();
    expect(config.source).toBe("mock");
    expect(config.data).toEqual(createMockProviderConfigView());
    const save = await mockBridge.saveProviderConfig({ providers: [], provider: null });
    expect(save.source).toBe("mock");
    expect(save.error).toContain("Web preview");
    expect(save.data.simulated).toBe(true);
    expect(save.data.state).toBe("mock");
  });
});
