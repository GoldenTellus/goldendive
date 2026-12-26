// Read-only local trace diagnostics DTO (mirrors Tauri traces_settings_get).

export const MOCK_TRACE_SETTINGS_DETAIL =
  "Web preview mock: local redacted traces (traces.jsonl) require the Tauri desktop runtime; no trace directory or events are read here.";

export interface TraceFileView {
  name: string;
  sizeBytes: number;
}

export interface TraceEventView {
  ts: number;
  runId: string;
  seq: number;
  kind: string;
  data: unknown;
}

export interface TraceSettingsView {
  dir: string;
  exists: boolean;
  /** ok | missing | invalid | unavailable | ipc_error | mock */
  state: string;
  files: TraceFileView[];
  totalBytes: number;
  events: TraceEventView[];
  truncated: boolean;
  error: string | null;
}

export function traceSettingsUnavailable(
  message: string,
  code = "ipc_error",
  command = "traces_settings_get",
): TraceSettingsView {
  return {
    dir: "",
    exists: false,
    state: code,
    files: [],
    totalBytes: 0,
    events: [],
    truncated: false,
    error: `${command} command failed: ${message}`,
  };
}

export function summarizeTraceData(data: unknown, maxChars = 240): string {
  let text: string;
  try {
    text = JSON.stringify(data) ?? String(data);
  } catch {
    text = String(data);
  }
  return text.length > maxChars ? `${text.slice(0, maxChars)}…` : text;
}
