// Skills settings DTO (mirrors Tauri skills_settings_get/read).

export const MOCK_SKILLS_SETTINGS_DETAIL =
  "Web preview mock: local/synced Markdown playbooks and plugin manifests require the Tauri desktop runtime. No skill, plugin or catalog state is read here.";

export interface SkillRowView {
  id: string;
  name: string;
  description: string;
  /** local | synced */
  source: string;
  triggers: string[];
  overridden: boolean;
  chars: number;
  file: string;
}

export interface PlaybookErrorView {
  file: string;
  code: string;
  error: string;
}

export interface PlaybooksView {
  dir: string;
  exists: boolean;
  /** ok | missing | invalid | unavailable | mock | ipc_error */
  state: string;
  skills: SkillRowView[];
  errors: PlaybookErrorView[];
  error: string | null;
}

export interface PluginActionView {
  id: string;
  summary: string;
  mutating: boolean;
}

export interface PluginPermissionsView {
  apps: string[];
  needsForeground: boolean;
  writesFiles: boolean;
  network: boolean;
}

export interface PluginRowView {
  dirName: string;
  valid: boolean;
  id: string | null;
  name: string | null;
  version: string | null;
  license: string | null;
  source: string | null;
  catalogVersion: number | null;
  actions: PluginActionView[];
  permissions: PluginPermissionsView | null;
  error: string | null;
  errorCode: string | null;
}

export interface PluginsView {
  dir: string;
  exists: boolean;
  /** ok | missing | invalid | unavailable | mock | ipc_error */
  state: string;
  plugins: PluginRowView[];
  error: string | null;
}

export interface CatalogSummaryView {
  version: number;
  coreEntries: number;
  pluginActions: number;
}

export interface SkillsSettingsView {
  playbooks: PlaybooksView;
  plugins: PluginsView;
  catalog: CatalogSummaryView;
  note: string;
}

export interface SkillDetailView {
  id: string;
  name: string;
  description: string;
  source: string;
  triggers: string[];
  file: string;
  chars: number;
  truncated: boolean;
  body: string;
}

export function skillsSettingsUnavailable(
  message: string,
  code = "ipc_error",
  command = "skills_settings_get",
): SkillsSettingsView {
  const detail = `${command} failed: ${message}`;
  return {
    playbooks: {
      dir: "",
      exists: false,
      state: code,
      skills: [],
      errors: [],
      error: detail,
    },
    plugins: {
      dir: "",
      exists: false,
      state: code,
      plugins: [],
      error: detail,
    },
    catalog: { version: 0, coreEntries: 0, pluginActions: 0 },
    note: "Web preview or IPC failure: no playbooks, plugin manifests or catalog state are claimed.",
  };
}

export function skillSourceLabelKey(source: string): "skills.source.local" | "skills.source.synced" {
  return source === "synced" ? "skills.source.synced" : "skills.source.local";
}
