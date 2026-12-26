import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { createTauriBridge, TAURI_COMMANDS } from "./bridge";
import { MOCK_BROWSER_SETTINGS_DETAIL, type BrowserSettingsView } from "./browserSettings";
import { BrowserSettingsPanel } from "../components/settings/BrowserSettingsPanel";

const view: BrowserSettingsView = {
  configPath: "/tmp/browsers.json",
  failClosed: false,
  configError: null,
  configErrorCode: null,
  browsers: [
    { id: "chrome", name: "Google Chrome", bundle: "com.google.Chrome", enabled: true },
    { id: "safari", name: "Safari", bundle: "com.apple.Safari", enabled: false },
  ],
  firstUseAck: false,
  firstUsePrompt: true,
  mcpBrowserControl: { granted: false, grantedAt: null },
};

describe("browser settings bridge", () => {
  it("maps browser policy commands and App-only write args", async () => {
    const calls: { command: string; args?: Record<string, unknown> }[] = [];
    const bridge = createTauriBridge(async <T,>(command: string, args?: Record<string, unknown>) => {
      calls.push({ command, args });
      return view as T;
    });

    expect((await bridge.getBrowserSettings()).data).toEqual(view);
    expect((await bridge.setBrowserEnabled("chrome", false)).error).toBeUndefined();
    expect((await bridge.ackBrowserFirstUse()).source).toBe("tauri");
    expect((await bridge.setBrowserMcpGrant(true)).error).toBeUndefined();

    expect(calls).toEqual([
      { command: "browser_settings_get", args: undefined },
      { command: "browser_settings_set", args: { browser: "chrome", enabled: false } },
      { command: "browser_settings_ack", args: undefined },
      { command: "browser_settings_mcp_grant", args: { granted: true } },
    ]);
    expect(TAURI_COMMANDS).toContain("browser_settings_get");
    expect(TAURI_COMMANDS).toContain("browser_settings_set");
    expect(TAURI_COMMANDS).toContain("browser_settings_ack");
    expect(TAURI_COMMANDS).toContain("browser_settings_mcp_grant");
  });

  it("preserves structured policy errors without faking browser state", async () => {
    const bridge = createTauriBridge(async () => {
      throw { status: 500, code: "browser_config_corrupt", message: "invalid browsers.json" };
    });
    const result = await bridge.setBrowserEnabled("chrome", true);
    expect(result.source).toBe("tauri");
    expect(result.data.failClosed).toBe(true);
    expect(result.data.configErrorCode).toBe("browser_config_corrupt");
    expect(result.errorCode).toBe("browser_config_corrupt");
    expect(result.errorStatus).toBe(500);
  });

  it("renders an honest mock/unavailable browser settings panel in SSR", () => {
    const html = renderToStaticMarkup(<BrowserSettingsPanel />);
    expect(html).toContain("Browser control");
    expect(html).toContain(MOCK_BROWSER_SETTINGS_DETAIL);
  });
});
