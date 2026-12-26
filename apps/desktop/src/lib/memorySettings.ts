// Fastbrain SQLite memory settings DTO (mirrors Tauri memory_settings_*).

export const MOCK_MEMORY_SETTINGS_DETAIL =
  "Web preview mock: fastbrain SQLite memory (fastbrain-memory.sqlite) requires the Tauri desktop runtime; no memory database is read, garbage collected, or cleared here.";

export interface MemoryTableStatsView {
  name: string;
  rows: number;
  bytes: number;
}

export interface MemorySettingsView {
  path: string;
  exists: boolean;
  /** ok | missing | invalid | unavailable | ipc_error | mock */
  state: string;
  ttlDays: number;
  maxBytes: number;
  tables: MemoryTableStatsView[];
  totalRows: number;
  totalBytes: number;
  error: string | null;
}

export interface MemoryActionView {
  view: MemorySettingsView;
  tasks: number;
  files: number;
  historyItems: number;
  historyBlobs: number;
  total: number;
}

const DEFAULT_TTL_DAYS = 7;
const DEFAULT_MAX_BYTES = 256 * 1024 * 1024;

export function memorySettingsUnavailable(
  message: string,
  code = "ipc_error",
  command = "memory_settings_get",
): MemorySettingsView {
  return {
    path: "",
    exists: false,
    state: code,
    ttlDays: DEFAULT_TTL_DAYS,
    maxBytes: DEFAULT_MAX_BYTES,
    tables: [],
    totalRows: 0,
    totalBytes: 0,
    error: `${command} command failed: ${message}`,
  };
}

export function memoryActionUnavailable(
  message: string,
  code = "ipc_error",
  command = "memory_settings_gc",
): MemoryActionView {
  return {
    view: memorySettingsUnavailable(message, code, command),
    tasks: 0,
    files: 0,
    historyItems: 0,
    historyBlobs: 0,
    total: 0,
  };
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KiB", "MiB", "GiB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${unit === 0 ? Math.round(value) : value.toFixed(value >= 10 ? 1 : 2)} ${units[unit]}`;
}
