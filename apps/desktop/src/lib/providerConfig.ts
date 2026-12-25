// BYOK/provider config.json view types and draft helpers. Raw API keys never
// appear in these types, the bridge, or the UI: only `apiKeyEnv` env var names
// and a boolean `keyPresent` from the backend.

export interface ProviderEntry {
  name: string;
  baseUrl: string;
  model: string;
  apiKeyEnv: string | null;
  keyPresent: boolean;
  convention?: string;
  stream?: boolean;
  live?: boolean;
}

export interface ProviderConfigView {
  path: string;
  exists: boolean;
  /** ok | missing | invalid | mock | unavailable */
  state: string;
  providers: ProviderEntry[];
  selectedProvider: string | null;
  pollMs?: number;
  traces?: boolean;
  allowedProviders?: string[];
  allowedDeciders?: string[];
  error: string | null;
  note: string;
  simulated: boolean;
}

export interface ProviderDraftEntry {
  name: string;
  baseUrl: string;
  model: string;
  apiKeyEnv: string;
}

export interface ProviderConfigInput {
  providers: Array<{
    name: string;
    baseUrl: string;
    model: string;
    apiKeyEnv: string | null;
  }>;
  provider: string | null;
}

export const PROVIDER_CONFIG_NOTE =
  "Only environment variable names are stored in config.json; raw API keys are never accepted, returned or written to disk. Key presence is checked with the same env lookup as `goldendive doctor`.";

export const MOCK_PROVIDER_CONFIG_DETAIL =
  "Web preview mock: provider config.json read/validate/save requires the Tauri desktop runtime. No config is loaded, validated or written in the browser preview.";

export function createMockProviderConfigView(): ProviderConfigView {
  return {
    path: "",
    exists: false,
    state: "mock",
    providers: [],
    selectedProvider: null,
    error: null,
    note: MOCK_PROVIDER_CONFIG_DETAIL,
    simulated: true,
  };
}

export function providerConfigUnavailable(
  message: string,
  code = "ipc_error",
  command = "provider_config_get",
): ProviderConfigView {
  const detail = `Tauri ${command} command failed: ${message}. No provider config state is reported.`;
  return {
    path: "",
    exists: false,
    state: "unavailable",
    providers: [],
    selectedProvider: null,
    error: detail,
    note: detail,
    simulated: false,
  };
}

export function providerConfigErrorDetail(view: ProviderConfigView): string | null {
  if (view.error) return view.error;
  return null;
}

export function providerEntryToDraft(entry: ProviderEntry): ProviderDraftEntry {
  return {
    name: entry.name,
    baseUrl: entry.baseUrl,
    model: entry.model,
    apiKeyEnv: entry.apiKeyEnv ?? "",
  };
}

export function providerConfigToDraft(view: ProviderConfigView): {
  providers: ProviderDraftEntry[];
  provider: string | null;
} {
  return {
    providers: view.providers.map(providerEntryToDraft),
    provider: view.selectedProvider,
  };
}

export function emptyProviderDraft(): ProviderDraftEntry {
  return { name: "", baseUrl: "https://", model: "", apiKeyEnv: "" };
}

export function draftToProviderConfigInput(
  providers: ProviderDraftEntry[],
  provider: string | null,
): ProviderConfigInput {
  return {
    providers: providers.map((entry) => ({
      name: entry.name.trim(),
      baseUrl: entry.baseUrl.trim(),
      model: entry.model.trim(),
      apiKeyEnv: entry.apiKeyEnv.trim() === "" ? null : entry.apiKeyEnv.trim(),
    })),
    provider: provider === null || provider.trim() === "" ? null : provider.trim(),
  };
}

export function providerDraftEquals(
  providers: ProviderDraftEntry[],
  selected: string | null,
  view: ProviderConfigView,
): boolean {
  const base = providerConfigToDraft(view);
  const current = draftToProviderConfigInput(providers, selected);
  const saved = draftToProviderConfigInput(base.providers, base.provider);
  return JSON.stringify(current) === JSON.stringify(saved);
}

export function keyPresenceForDraft(
  view: ProviderConfigView,
  entry: ProviderDraftEntry,
): "present" | "missing" | "unknown" {
  const saved = view.providers.find((provider) => provider.name === entry.name.trim());
  if (!saved) return "unknown";
  if (!saved.apiKeyEnv) return "unknown";
  return saved.keyPresent ? "present" : "missing";
}
