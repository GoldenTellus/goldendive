// Connected Agents settings DTO (mirrors Tauri connected_agents_get).

export const MOCK_CONNECTED_AGENTS_DETAIL =
  "Web preview mock: Connected Agents presets are loaded by the Tauri backend, and the loopback goldendive serve /health probe requires the desktop runtime. No preset, service or client connection state is claimed here.";
export const DEFAULT_CONNECTED_AGENTS_ENDPOINT = "http://127.0.0.1:18790/mcp";

export interface AgentPresetView {
  id: string;
  name: string;
  /** desktop | cli */
  kind: string;
  summary: string;
  aliases: string[];
  detects: boolean;
  bundleId: string | null;
  configPath: string | null;
  snippetLanguage: string | null;
  snippet: string | null;
  handSteps: string[];
  prompt: string;
  pasteHint: string;
  /** Upstream OpenSkydive guide provenance only; not live goldendive E2E. */
  verifiedUpstream: boolean;
  guide: string | null;
  endpoint: string;
}

export interface ConnectedAgentsServiceProbe {
  /** ok | unreachable | timeout | malformed | http_error | unauthorized | unavailable | mock | ipc_error */
  state: string;
  available: boolean;
  code: string;
  simulated: boolean;
  liveProbe: boolean;
  detail: string;
  host: string;
  port: number;
  status: string | null;
  version: string | null;
  server: string | null;
  sessions: number | null;
}

export interface AgentUsageView {
  client: string;
  calls: number;
  failures: number;
  /** Unix epoch seconds of the last recorded call. */
  lastSeen: number;
}

export interface ConnectedAgentsView {
  endpoint: string;
  port: number;
  service: ConnectedAgentsServiceProbe;
  presets: AgentPresetView[];
  usage: AgentUsageView[];
  usageTracked: boolean;
  usageError: string | null;
  note: string;
}

export function connectedAgentsUnavailable(
  message: string,
  code = "ipc_error",
  command = "connected_agents_get",
): ConnectedAgentsView {
  return {
    endpoint: DEFAULT_CONNECTED_AGENTS_ENDPOINT,
    port: 18790,
    service: {
      state: code,
      available: false,
      code,
      simulated: code === "mock",
      liveProbe: false,
      detail: `${command} failed: ${message}`,
      host: "127.0.0.1",
      port: 18790,
      status: null,
      version: null,
      server: null,
      sessions: null,
    },
    presets: [],
    usage: [],
    usageTracked: false,
    usageError: null,
    note: "Web preview or IPC failure: no presets, service probe or client usage are claimed.",
  };
}

export function presetKindLabelKey(kind: string): "connectedAgents.kind.desktop" | "connectedAgents.kind.cli" {
  return kind === "cli" ? "connectedAgents.kind.cli" : "connectedAgents.kind.desktop";
}
