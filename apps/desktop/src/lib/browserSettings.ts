// Browser control policy settings DTO (mirrors gd-mcp `/browsers` status_json).

export const MOCK_BROWSER_SETTINGS_DETAIL =
  "Web preview mock: browser control policy (browsers.json) requires the Tauri desktop runtime; no OS browser policy is read or written here.";

export interface BrowserEntryView {
  id: string;
  name: string;
  bundle: string;
  enabled: boolean;
}

export interface BrowserSettingsView {
  configPath: string;
  failClosed: boolean;
  configError: string | null;
  configErrorCode: string | null;
  browsers: BrowserEntryView[];
  firstUseAck: boolean;
  firstUsePrompt: boolean;
  mcpBrowserControl: {
    granted: boolean;
    grantedAt: string | null;
  };
}

export function browserSettingsUnavailable(
  message: string,
  code = "ipc_error",
  command = "browser_settings_get",
): BrowserSettingsView {
  return {
    configPath: "",
    failClosed: true,
    configError: `${command} command failed: ${message}`,
    configErrorCode: code,
    browsers: [],
    firstUseAck: false,
    firstUsePrompt: true,
    mcpBrowserControl: { granted: false, grantedAt: null },
  };
}

export function enabledBrowserCount(view: BrowserSettingsView): number {
  return view.browsers.filter((browser) => browser.enabled).length;
}
