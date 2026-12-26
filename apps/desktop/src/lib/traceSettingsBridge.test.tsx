import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { createTauriBridge, TAURI_COMMANDS } from "./bridge";
import {
  MOCK_TRACE_SETTINGS_DETAIL,
  summarizeTraceData,
  type TraceSettingsView,
} from "./traceSettings";
import { TraceSettingsPanel } from "../components/settings/TraceSettingsPanel";

const view: TraceSettingsView = {
  dir: "/tmp/traces",
  exists: true,
  state: "ok",
  files: [{ name: "traces.jsonl", sizeBytes: 2048 }],
  totalBytes: 2048,
  events: [{ ts: 1700000000, runId: "run-1", seq: 9, kind: "step", data: { ok: true } }],
  truncated: false,
  error: null,
};

describe("trace settings bridge", () => {
  it("maps traces_settings_get with limit and preserves errors", async () => {
    const calls: { command: string; args?: Record<string, unknown> }[] = [];
    const bridge = createTauriBridge(async <T,>(command: string, args?: Record<string, unknown>) => {
      calls.push({ command, args });
      return view as T;
    });
    expect((await bridge.getTraceSettings(20)).data).toEqual(view);
    expect((await bridge.getTraceSettings()).error).toBeUndefined();
    expect(calls).toEqual([
      { command: "traces_settings_get", args: { limit: 20 } },
      { command: "traces_settings_get", args: undefined },
    ]);
    expect(TAURI_COMMANDS).toContain("traces_settings_get");

    const failing = createTauriBridge(async () => {
      throw { status: 500, code: "io_error", message: "boom" };
    });
    const failed = await failing.getTraceSettings();
    expect(failed.errorCode).toBe("io_error");
    expect(failed.data.state).toBe("ipc_error");
    expect(summarizeTraceData({ a: "x".repeat(50) }, 10)).toBe('{"a":"xxxx…');
  });

  it("renders an honest mock trace panel in SSR", () => {
    const html = renderToStaticMarkup(<TraceSettingsPanel />);
    expect(html).toContain("Local history / traces");
    expect(html).toContain(MOCK_TRACE_SETTINGS_DETAIL);
  });
});
