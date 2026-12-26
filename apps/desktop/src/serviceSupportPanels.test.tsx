import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { BackendSnapshot } from "./hooks/useBackend";
import { createMockBackendData } from "./lib/bridge";
import { createMockPanelSnapshot } from "./lib/panelWindows";
import { defaultOnboarding } from "./lib/onboarding";
import { defaultSettings } from "./lib/settings";
import { ServicePanel, SupportPanel } from "./components/settings/ServiceSupportPanels";

function snapshot(): BackendSnapshot {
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
    panels: createMockPanelSnapshot(),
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

function props() {
  const backend = snapshot();
  return {
    backend,
    settings: defaultSettings(),
    onboarding: defaultOnboarding(),
    onChange: () => {},
    onNavigate: () => {},
  };
}

describe("service and support settings panels", () => {
  it("renders real backend snapshot fields in Service", () => {
    const html = renderToStaticMarkup(<ServicePanel {...props()} />);
    expect(html).toContain("Version / build");
    expect(html).toContain("Helper probe");
    expect(html).toContain("Relay probe");
    expect(html).toContain("Session state");
    expect(html).toContain("Permission preflight");
    expect(html).toContain("Registered Tauri commands");
    expect(html).toContain("No network calls, telemetry, or automatic helper start here.");
  });

  it("renders local-only support diagnostics and redacted summary", () => {
    const html = renderToStaticMarkup(<SupportPanel {...props()} />);
    expect(html).toContain("Local support diagnostics only");
    expect(html).toContain("Copy diagnostics summary");
    expect(html).toContain("no keys, tokens, transcripts or prompts included");
    expect(html).toContain("Consent gate");
    expect(html).toContain("Export diagnostics file");
    expect(html).toContain("Writes only the redacted local summary above to state_dir/diagnostics");
  });
});
