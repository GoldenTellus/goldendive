// Local-only Support diagnostics file export DTO (mirrors Tauri diagnostics_export).

export const MOCK_DIAGNOSTICS_EXPORT_DETAIL =
  "Web preview mock: local diagnostics file export requires the Tauri desktop runtime; no file is written in the browser preview.";

export interface DiagnosticsExportView {
  path: string;
  bytes: number;
  note: string;
}
