import { describe, expect, it } from "vitest";
import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { HelperLifecycleView } from "./components/helper/HelperLifecyclePanel";
import { HelperLifecycleCard } from "./components/helper/HelperLifecyclePanel";
import { ProviderByokPanel, ProviderByokView } from "./components/settings/ProviderByokPanel";
import { createMockBackendData, type HelperLifecycleStatus } from "./lib/bridge";
import { createMockProviderConfigView, PROVIDER_CONFIG_NOTE, type ProviderConfigView } from "./lib/providerConfig";
import { HELPER_TCC_NOTE } from "./lib/helperLifecycle";
import type { BackendSnapshot } from "./hooks/useBackend";
import { defaultSettings } from "./lib/settings";
import { defaultOnboarding } from "./lib/onboarding";
import { SettingsScreen } from "./screens/SettingsScreen";

function render(node: ReactNode): string {
  return renderToStaticMarkup(node);
}

function lifecycle(overrides: Partial<HelperLifecycleStatus> = {}): HelperLifecycleStatus {
  return {
    state: "running",
    ok: true,
    code: "started",
    detail: "helper started by this app (pid=4242) at /tmp/native.sock",
    simulated: false,
    liveProbe: true,
    ownedByApp: true,
    running: true,
    socketPath: "/tmp/native.sock",
    pid: 4242,
    startedAtMs: 1234,
    tokenInMemory: true,
    authRequired: true,
    helperVersion: "0.1.0",
    health: createMockBackendData().helper,
    preflight: {
      binaryPath: "/Applications/goldendive.app/Contents/MacOS/goldendive",
      binaryExists: true,
      binaryExecutable: true,
      tccProbed: true,
      tccNote: HELPER_TCC_NOTE,
      accessibility: true,
      screenRecording: false,
      inputMonitoring: null,
      issues: [],
    },
    outputTail: null,
    lastError: null,
    ...overrides,
  };
}

function lifecycleProps(status: HelperLifecycleStatus, overrides: Partial<Parameters<typeof HelperLifecycleView>[0]> = {}) {
  return {
    status,
    source: "tauri" as const,
    busy: "idle" as const,
    error: null,
    errorCode: null,
    onStart: () => {},
    onStop: () => {},
    onRefresh: () => {},
    ...overrides,
  };
}

function providerView(overrides: Partial<ProviderConfigView> = {}): ProviderConfigView {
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

function providerProps(view: ProviderConfigView, overrides: Partial<Parameters<typeof ProviderByokView>[0]> = {}) {
  const entries = view.providers.map((entry) => ({
    name: entry.name,
    baseUrl: entry.baseUrl,
    model: entry.model,
    apiKeyEnv: entry.apiKeyEnv ?? "",
  }));
  return {
    view,
    providers: entries,
    selectedProvider: view.selectedProvider,
    loading: false,
    saving: false,
    dirty: false,
    saved: false,
    error: null,
    errorCode: null,
    errorStatus: null,
    onChangeProvider: () => {},
    onAddProvider: () => {},
    onRemoveProvider: () => {},
    onSelectProvider: () => {},
    onSave: () => {},
    onRefresh: () => {},
    onReset: () => {},
    ...overrides,
  };
}

function mockSnapshot(): BackendSnapshot {
  const mock = createMockBackendData();
  return {
    loading: false,
    source: "mock",
    error: null,
    status: mock.status,
    version: mock.version,
    helper: mock.helper,
    relay: mock.relay,
    permissions: mock.permissions,
    specs: mock.specs,
    panels: mock.panels,
    panelError: null,
    refreshingPermissions: false,
    refreshPermissions: async () => {},
    refreshAll: async () => {},
    openPanel: async () => {},
    closePanel: async () => {},
    hidePanels: async () => {},
    setPanelClickThrough: async () => {},
  };
}

describe("helper lifecycle UI states", () => {
  it("renders owned running helper with socket, preflight, TCC note and token-in-memory bool", () => {
    const html = render(<HelperLifecycleView {...lifecycleProps(lifecycle())} />);
    expect(html).toContain("running (started by app)");
    expect(html).toContain("/tmp/native.sock");
    expect(html).toContain("started by this app");
    expect(html).toContain("token in memory (never shown)");
    expect(html).toContain("pid 4242");
    expect(html).toContain("TCC identity");
    expect(html).toContain("never runs tccutil");
    expect(html).toContain("Start helper");
    expect(html).toContain("Stop helper");
    expect(html).toContain("executable");
  });

  it("renders auth-required external helper honestly without fake success", () => {
    const status = lifecycle({
      state: "auth_required",
      ok: false,
      code: "auth_failed",
      detail: "external helper requires auth token",
      ownedByApp: false,
      running: true,
      tokenInMemory: false,
    });
    const html = render(<HelperLifecycleView {...lifecycleProps(status)} />);
    expect(html).toContain("auth required");
    expect(html).toContain("Auth required");
    expect(html).toContain("GOLDENDIVE_HELPER_TOKEN");
    expect(html).toContain("no token in memory");
    expect(html).not.toContain("token in memory (never shown)");
  });

  it("renders external running helper with Stop disabled semantics", () => {
    const status = lifecycle({
      state: "external",
      ok: true,
      code: "already_running",
      detail: "external helper running",
      ownedByApp: false,
      running: true,
      tokenInMemory: false,
    });
    const html = render(<HelperLifecycleView {...lifecycleProps(status)} />);
    expect(html).toContain("external helper running");
    expect(html).toContain("external process");
    expect(html).toContain("Stop helper is disabled");
  });

  it("renders mock preview clearly labelled with controls disabled", () => {
    const status = lifecycle({
      state: "mock",
      ok: false,
      code: "mock",
      detail: "Web preview mock",
      simulated: true,
      liveProbe: false,
      ownedByApp: false,
      running: false,
      tokenInMemory: false,
      preflight: {
        binaryPath: "",
        binaryExists: false,
        binaryExecutable: false,
        tccProbed: false,
        tccNote: HELPER_TCC_NOTE,
        accessibility: null,
        screenRecording: null,
        inputMonitoring: null,
        issues: ["mock"],
      },
    });
    const html = render(
      <HelperLifecycleView {...lifecycleProps(status, { source: "mock" })} />,
    );
    expect(html).toContain("mock preview");
    expect(html).toContain("Web preview mock");
    expect(html).toContain("No helper process is");
    expect((html.match(/disabled=""/g) ?? []).length).toBeGreaterThanOrEqual(2);
  });

  it("renders structured error, preflight issues and bounded redacted output", () => {
    const status = lifecycle({
      state: "error",
      ok: false,
      code: "helper_start_timeout",
      detail: "helper did not become ready",
      ownedByApp: false,
      running: false,
      tokenInMemory: false,
      outputTail: "stderr: token=[REDACTED]",
      preflight: {
        ...lifecycle().preflight,
        binaryExists: false,
        binaryExecutable: false,
        issues: ["helper binary not found: /tmp/missing"],
      },
    });
    const html = render(
      <HelperLifecycleView
        {...lifecycleProps(status, {
          error: "helper did not become ready within 5000 ms",
          errorCode: "helper_start_timeout",
        })}
      />,
    );
    expect(html).toContain("helper_start_timeout");
    expect(html).toContain("Preflight:");
    expect(html).toContain("helper binary not found");
    expect(html).toContain("helper output (bounded, redacted)");
    expect(html).toContain("[REDACTED]");
  });

  it("renders the Home helper card and Settings helper/BYOK sections", () => {
    const card = render(<HelperLifecycleCard />);
    expect(card).toContain("Helper process");
    expect(card).toContain("Explicit local helper lifecycle");
    expect(card).toContain("web preview mock");
    const settings = render(
      <SettingsScreen
        settings={defaultSettings()}
        onChange={() => {}}
        onboarding={defaultOnboarding()}
        backend={mockSnapshot()}
        onNavigate={() => {}}
      />,
    );
    expect(settings).toContain("Helper process");
    expect(settings).toContain("BYOK Providers");
    expect(settings).toContain("TCC identity");
    expect(settings).toContain("raw API keys");
  });
});

describe("BYOK provider settings UI states", () => {
  it("renders editable provider rows with env presence and no raw key value input", () => {
    const html = render(<ProviderByokView {...providerProps(providerView())} />);
    expect(html).toContain("/Users/alice/.config/goldendive/config.json");
    expect(html).toContain("validated by gd-config");
    expect(html).toContain('value="openai"');
    expect(html).toContain('value="https://api.openai.com/v1"');
    expect(html).toContain('value="gpt-4.1-mini"');
    expect(html).toContain('value="OPENAI_API_KEY"');
    expect(html).toContain("env var present");
    expect(html).toContain("env var missing");
    expect(html).toContain("raw API keys are rejected");
    expect(html).not.toContain('type="password"');
    expect(html).toContain("Default provider");
    expect(html).toContain("Save &amp; validate");
  });

  it("renders gd-config validation errors and does not claim saved success", () => {
    const html = render(
      <ProviderByokView
        {...providerProps(providerView(), {
          error: "api_key_env must be an environment variable name, not a secret value",
          errorCode: "invalid_api_key_env",
          errorStatus: 400,
          dirty: true,
        })}
      />,
    );
    expect(html).toContain("invalid_api_key_env");
    expect(html).toContain("environment variable name");
    expect(html).toContain("status 400");
    expect(html).not.toContain("Saved and validated by gd-config");
  });

  it("renders invalid existing config state", () => {
    const html = render(
      <ProviderByokView
        {...providerProps(
          providerView({ state: "invalid", exists: true, providers: [], selectedProvider: null, error: "config unreadable: bad json" }),
        )}
      />,
    );
    expect(html).toContain("invalid");
    expect(html).toContain("config unreadable: bad json");
    expect(html).toContain("No providers configured");
  });

  it("only shows saved success when backend confirmed ok state", () => {
    const html = render(
      <ProviderByokView {...providerProps(providerView(), { saved: true })} />,
    );
    expect(html).toContain("Saved and validated by gd-config");
    expect(html).toContain("Raw API keys were never stored");
  });

  it("labels the web preview mock and disables editing/saving", () => {
    const view = createMockProviderConfigView();
    const html = render(<ProviderByokView {...providerProps(view)} />);
    expect(html).toContain("Web preview mock");
    expect(html).toContain("cannot be loaded");
    expect(html).toContain("No providers configured");
    expect((html.match(/disabled=""/g) ?? []).length).toBeGreaterThanOrEqual(3);
    const panel = render(<ProviderByokPanel />);
    expect(panel).toContain("Web preview mock");
    expect(panel).toContain("No providers configured");
  });
});
