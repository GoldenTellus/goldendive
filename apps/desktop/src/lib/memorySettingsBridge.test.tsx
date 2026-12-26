import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { createTauriBridge, TAURI_COMMANDS } from "./bridge";
import {
  MOCK_MEMORY_SETTINGS_DETAIL,
  formatBytes,
  type MemoryActionView,
  type MemorySettingsView,
} from "./memorySettings";
import { MemorySettingsPanel } from "../components/settings/MemorySettingsPanel";

const view: MemorySettingsView = {
  path: "/tmp/fastbrain-memory.sqlite",
  exists: true,
  state: "ok",
  ttlDays: 7,
  maxBytes: 268435456,
  tables: [
    { name: "tasks", rows: 2, bytes: 300 },
    { name: "files", rows: 0, bytes: 0 },
    { name: "history_items", rows: 1, bytes: 120 },
    { name: "history_blobs", rows: 0, bytes: 0 },
  ],
  totalRows: 3,
  totalBytes: 420,
  error: null,
};
const action: MemoryActionView = {
  view,
  tasks: 2,
  files: 0,
  historyItems: 1,
  historyBlobs: 0,
  total: 3,
};

describe("memory settings bridge", () => {
  it("maps memory_settings_get/gc/clear and confirm arg", async () => {
    const calls: { command: string; args?: Record<string, unknown> }[] = [];
    const bridge = createTauriBridge(async <T,>(command: string, args?: Record<string, unknown>) => {
      calls.push({ command, args });
      return (command === "memory_settings_get" ? view : action) as T;
    });
    expect((await bridge.getMemorySettings()).data).toEqual(view);
    expect((await bridge.gcMemory()).data.total).toBe(3);
    expect((await bridge.clearMemory(true)).error).toBeUndefined();
    expect(calls).toEqual([
      { command: "memory_settings_get", args: undefined },
      { command: "memory_settings_gc", args: undefined },
      { command: "memory_settings_clear", args: { confirm: true } },
    ]);
    expect(TAURI_COMMANDS).toContain("memory_settings_get");
    expect(TAURI_COMMANDS).toContain("memory_settings_gc");
    expect(TAURI_COMMANDS).toContain("memory_settings_clear");
  });

  it("preserves structured errors and formats bytes", async () => {
    const bridge = createTauriBridge(async () => {
      throw { status: 400, code: "confirmation_required", message: "confirm required" };
    });
    const result = await bridge.clearMemory(false);
    expect(result.source).toBe("tauri");
    expect(result.errorCode).toBe("confirmation_required");
    expect(result.errorStatus).toBe(400);
    expect(result.data.view.state).toBe("confirmation_required");
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1024)).toBe("1.00 KiB");
    expect(formatBytes(5 * 1024 * 1024)).toBe("5.00 MiB");
  });

  it("renders an honest mock/unavailable memory panel in SSR", () => {
    const html = renderToStaticMarkup(<MemorySettingsPanel />);
    expect(html).toContain("Fastbrain memory");
    expect(html).toContain(MOCK_MEMORY_SETTINGS_DETAIL);
  });
});
