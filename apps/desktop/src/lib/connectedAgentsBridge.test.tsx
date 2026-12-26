import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { createTauriBridge, TAURI_COMMANDS } from "./bridge";
import {
  MOCK_CONNECTED_AGENTS_DETAIL,
  presetKindLabelKey,
  type ConnectedAgentsView,
} from "./connectedAgents";
import {
  ConnectedAgentsContent,
  ConnectedAgentsPanel,
} from "../components/settings/ConnectedAgentsPanel";

const view: ConnectedAgentsView = {
  endpoint: "http://127.0.0.1:18790/mcp",
  port: 18790,
  service: {
    state: "ok",
    available: true,
    code: "ok",
    simulated: false,
    liveProbe: true,
    detail: "goldendive serve /health responded ok",
    host: "127.0.0.1",
    port: 18790,
    status: "ok",
    version: "1.0.0",
    server: "goldendive-mcp",
    sessions: 2,
  },
  presets: [
    {
      id: "opencode",
      name: "OpenCode",
      kind: "cli",
      summary: "The open-source coding agent for the terminal.",
      aliases: ["opencode"],
      detects: true,
      bundleId: null,
      configPath: "~/.config/opencode/opencode.json",
      snippetLanguage: "json",
      snippet: "{\n  \"mcp\": {}\n}",
      handSteps: ["Add this to ~/.config/opencode/opencode.json"],
      prompt: "Connect goldendive to OpenCode.",
      pasteHint: "Paste it into OpenCode and send it.",
      verifiedUpstream: true,
      guide: "opencode",
      endpoint: "http://127.0.0.1:18790/mcp?client=opencode",
    },
    {
      id: "codex",
      name: "Codex",
      kind: "cli",
      summary: "OpenAI's coding agent CLI.",
      aliases: ["codex"],
      detects: true,
      bundleId: null,
      configPath: null,
      snippetLanguage: "sh",
      snippet: "codex mcp add goldendive --url 'http://127.0.0.1:18790/mcp?client=codex'",
      handSteps: ["Run this in Terminal:"],
      prompt: "Connect goldendive to Codex.",
      pasteHint: "Paste it into Codex and send it.",
      verifiedUpstream: false,
      guide: null,
      endpoint: "http://127.0.0.1:18790/mcp?client=codex",
    },
  ],
  usage: [],
  usageTracked: false,
  usageError: null,
  note: "Read-only presets; no Connected state is inferred.",
};

describe("connected agents bridge", () => {
  it("maps connected_agents_get and preserves structured errors", async () => {
    const calls: { command: string; args?: Record<string, unknown> }[] = [];
    const bridge = createTauriBridge(async <T,>(command: string, args?: Record<string, unknown>) => {
      calls.push({ command, args });
      return view as T;
    });
    expect((await bridge.getConnectedAgents()).data).toEqual(view);
    expect(calls).toEqual([{ command: "connected_agents_get", args: undefined }]);
    expect(TAURI_COMMANDS).toContain("connected_agents_get");

    const failing = createTauriBridge(async () => {
      throw { status: 503, code: "probe_failed", message: "boom" };
    });
    const failed = await failing.getConnectedAgents();
    expect(failed.errorCode).toBe("probe_failed");
    expect(failed.errorStatus).toBe(503);
    expect(failed.data.service.state).toBe("probe_failed");
    expect(failed.data.presets).toEqual([]);
  });

  it("renders presets, verification provenance and honest untracked activity", () => {
    const html = renderToStaticMarkup(
      <ConnectedAgentsContent
        view={view}
        source="tauri"
        loading={false}
        error={null}
        onRefresh={() => {}}
      />,
    );
    expect(html).toContain("Connected Agents");
    expect(html).toContain("http://127.0.0.1:18790/mcp");
    expect(html).toContain("data-testid=\"agent-preset-opencode\"");
    expect(html).toContain("data-upstream-verified=\"true\"");
    expect(html).toContain("data-testid=\"agent-preset-codex\"");
    expect(html).toContain("data-upstream-verified=\"false\"");
    expect(html).toContain("Upstream-verified guide");
    expect(html).toContain("Client usage is not tracked yet");
    expect(html).toContain("does not host /mcp");
    expect(html).toContain("Cursor is not part of the frozen upstream 12");
  });

  it("renders tracked local usage rows and empty/error states honestly", () => {
    const tracked: ConnectedAgentsView = {
      ...view,
      usage: [
        { client: "opencode", calls: 3, failures: 1, lastSeen: 1700000010 },
        { client: "custom-client", calls: 1, failures: 0, lastSeen: 1700000000 },
      ],
      usageTracked: true,
      usageError: null,
    };
    const html = renderToStaticMarkup(
      <ConnectedAgentsContent
        view={tracked}
        source="tauri"
        loading={false}
        error={null}
        onRefresh={() => {}}
      />,
    );
    expect(html).toContain("data-testid=\"agent-usage-opencode\"");
    expect(html).toContain("OpenCode");
    expect(html).toContain("3 call(s) · 1 failure(s)");
    expect(html).toContain("2023-11-14 22:13:30 UTC");
    expect(html).toContain("custom-client");
    expect(html).not.toContain("Client usage is not tracked yet");

    const empty = renderToStaticMarkup(
      <ConnectedAgentsContent
        view={{ ...view, usageTracked: true, usage: [], usageError: null }}
        source="tauri"
        loading={false}
        error={null}
        onRefresh={() => {}}
      />,
    );
    expect(empty).toContain("No /mcp client calls recorded yet");

    const invalidLog = renderToStaticMarkup(
      <ConnectedAgentsContent
        view={{ ...view, usageTracked: true, usage: [], usageError: "usage log must be a regular non-symlink file" }}
        source="tauri"
        loading={false}
        error={null}
        onRefresh={() => {}}
      />,
    );
    expect(invalidLog).toContain("Usage log ignored");
    expect(invalidLog).toContain("non-symlink");
  });

  it("renders an explicit mock panel without claiming presets or service state", () => {
    const html = renderToStaticMarkup(<ConnectedAgentsPanel />);
    expect(html).toContain(MOCK_CONNECTED_AGENTS_DETAIL);
    expect(html).not.toContain("agent-preset-opencode");
    expect(presetKindLabelKey("cli")).toBe("connectedAgents.kind.cli");
    expect(presetKindLabelKey("desktop")).toBe("connectedAgents.kind.desktop");
  });
});
