import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { createTauriBridge, TAURI_COMMANDS } from "./bridge";
import { SupportPanel } from "../components/settings/ServiceSupportPanels";
import { createMockBackendData } from "./bridge";
import { createMockPanelSnapshot } from "./panelWindows";
import { defaultOnboarding } from "./onboarding";
import { defaultSettings } from "./settings";

describe("diagnostics export bridge", () => {
  it("maps diagnostics_export summary and preserves structured errors", async () => {
    const calls: { command: string; args?: Record<string, unknown> }[] = [];
    const view = { path: "/tmp/state/diagnostics/x.json", bytes: 12, note: "local" };
    const bridge = createTauriBridge(async <T,>(command: string, args?: Record<string, unknown>) => {
      calls.push({ command, args });
      return view as T;
    });
    expect((await bridge.exportDiagnostics('{"ok":true}')).data).toEqual(view);
    expect(calls).toEqual([{ command: "diagnostics_export", args: { summary: '{"ok":true}' } }]);
    expect(TAURI_COMMANDS).toContain("diagnostics_export");

    const failing = createTauriBridge(async () => {
      throw { status: 400, code: "invalid_args", message: "bad json" };
    });
    const failed = await failing.exportDiagnostics("nope");
    expect(failed.data).toBeNull();
    expect(failed.errorCode).toBe("invalid_args");
    expect(failed.errorStatus).toBe(400);
  });

  it("renders the export button in SupportPanel SSR", () => {
    const mock = createMockBackendData();
    const html = renderToStaticMarkup(
      <SupportPanel
        backend={{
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
        }}
        settings={defaultSettings()}
        onboarding={defaultOnboarding()}
        onChange={() => {}}
        onNavigate={() => {}}
      />,
    );
    expect(html).toContain("Export diagnostics file");
    expect(html).toContain("state_dir/diagnostics");
  });
});
