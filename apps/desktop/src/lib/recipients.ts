// First-use disclosure recipients (ADR-0001 §行为不变量 10 / scope B-04).
// Recipients = union of planner/live/STT/decider/key providers; loopback/local models are excluded.

export type RecipientScope = "planner" | "live" | "stt" | "decider" | "key";

export interface ProviderOption {
  value: string;
  label: string;
  /** Host name shown in disclosure; omitted for local/loopback providers. */
  recipient?: string;
  local?: boolean;
}

export const PROVIDER_OPTIONS: Record<RecipientScope, readonly ProviderOption[]> = {
  planner: [
    { value: "qwen-direct", label: "Qwen Direct (DashScope)", recipient: "dashscope.aliyuncs.com" },
    { value: "openai", label: "OpenAI", recipient: "api.openai.com" },
    { value: "anthropic", label: "Anthropic", recipient: "api.anthropic.com" },
    { value: "local-ollama", label: "Ollama (loopback local model)", local: true },
  ],
  live: [
    { value: "seed-realtime", label: "Seed Realtime (Volcengine)", recipient: "ark.cn-beijing.volces.com" },
    { value: "qwen-live", label: "Qwen Omni Realtime (DashScope)", recipient: "dashscope.aliyuncs.com" },
    { value: "off", label: "Off (no realtime channel)", local: true },
  ],
  stt: [
    { value: "local-whisper", label: "Whisper (local)", local: true },
    { value: "openai-stt", label: "OpenAI STT", recipient: "api.openai.com" },
    { value: "dashscope-stt", label: "DashScope STT", recipient: "dashscope.aliyuncs.com" },
  ],
  decider: [
    { value: "local", label: "Local decider", local: true },
    { value: "openai-decider", label: "OpenAI decider", recipient: "api.openai.com" },
  ],
  key: [{ value: "keychain", label: "macOS Keychain (local)", local: true }],
};

export interface ModelSelection {
  planner: string;
  live: string;
  stt: string;
  decider: string;
  key: string;
}

export const DEFAULT_MODEL_SELECTION: ModelSelection = {
  planner: "qwen-direct",
  live: "seed-realtime",
  stt: "local-whisper",
  decider: "local",
  key: "keychain",
};

export const LOCAL_MODEL_SELECTION: ModelSelection = {
  planner: "local-ollama",
  live: "off",
  stt: "local-whisper",
  decider: "local",
  key: "keychain",
};

export function providerOption(scope: RecipientScope, value: string): ProviderOption | undefined {
  return PROVIDER_OPTIONS[scope].find((option) => option.value === value);
}

export interface RecipientBreakdown {
  host: string;
  scopes: RecipientScope[];
}

export function recipientBreakdown(selection: ModelSelection): RecipientBreakdown[] {
  const byHost = new Map<string, Set<RecipientScope>>();
  (Object.keys(PROVIDER_OPTIONS) as RecipientScope[]).forEach((scope) => {
    const option = providerOption(scope, selection[scope]);
    if (!option || option.local || !option.recipient) return;
    const host = option.recipient.trim().toLowerCase();
    if (!host) return;
    const scopes = byHost.get(host) ?? new Set<RecipientScope>();
    scopes.add(scope);
    byHost.set(host, scopes);
  });
  return [...byHost.entries()]
    .map(([host, scopes]) => ({ host, scopes: [...scopes] }))
    .sort((a, b) => a.host.localeCompare(b.host));
}

/** Sorted unique external recipient hosts; local/loopback providers are never listed. */
export function computeRecipients(selection: ModelSelection): string[] {
  return recipientBreakdown(selection).map((entry) => entry.host);
}

export function sanitizeModelSelection(partial: unknown): ModelSelection {
  if (!partial || typeof partial !== "object") return { ...DEFAULT_MODEL_SELECTION };
  const record = partial as Partial<Record<RecipientScope, unknown>>;
  const next = { ...DEFAULT_MODEL_SELECTION };
  (Object.keys(PROVIDER_OPTIONS) as RecipientScope[]).forEach((scope) => {
    const value = record[scope];
    if (typeof value === "string" && providerOption(scope, value)) next[scope] = value;
  });
  return next;
}
