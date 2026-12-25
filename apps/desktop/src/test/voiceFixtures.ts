// Shared fixtures for desktop voice bridge/store/UI tests.

import type { DesktopBridge } from "../lib/bridgeTypes";
import { mockBridge } from "../lib/bridgeMock";
import type { ProviderConfigView } from "../lib/providerConfig";
import type { VoiceState } from "../lib/voiceStoreTypes";
import type {
  VoiceDispatchView,
  VoiceEventView,
  VoiceOutcomeView,
  VoiceStatusView,
  VoiceTurnView,
} from "../lib/voiceRuntime";
import { task as sessionTask } from "./sessionFixtures";

export function voiceStatus(overrides: Partial<VoiceStatusView> = {}): VoiceStatusView {
  return {
    state: "idle",
    active: false,
    muted: false,
    helperAvailable: true,
    helperCode: "ok",
    engineReady: false,
    mode: null,
    pendingTurns: 0,
    ...overrides,
  };
}

export function runningVoiceStatus(overrides: Partial<VoiceStatusView> = {}): VoiceStatusView {
  return voiceStatus({
    state: "running",
    active: true,
    engineReady: true,
    helperAvailable: true,
    helperCode: null,
    mode: "continuous",
    ...overrides,
  });
}

export function voiceEvent(overrides: Partial<VoiceEventView> = {}): VoiceEventView {
  return {
    kind: "started",
    state: "running",
    ...overrides,
  };
}

export function voiceOutcome(overrides: Partial<VoiceOutcomeView> = {}): VoiceOutcomeView {
  return {
    status: voiceStatus(),
    events: [],
    ...overrides,
  };
}

export function voiceTurn(overrides: Partial<VoiceTurnView> = {}): VoiceTurnView {
  return {
    utteranceId: 1,
    text: "click 10 20",
    source: "cloud",
    atMs: 1_000,
    ...overrides,
  };
}

export function voiceDispatchView(overrides: Partial<VoiceDispatchView> = {}): VoiceDispatchView {
  return {
    mode: "dry-run",
    turns: [
      {
        utteranceId: 1,
        source: "cloud",
        atMs: 1_000,
        task: sessionTask({ taskId: "task-9", summary: "dry-run · 1 step(s): click" }),
        error: null,
      },
    ],
    ...overrides,
  };
}

export function voiceState(overrides: Partial<VoiceState> = {}): VoiceState {
  return {
    status: voiceStatus(),
    source: "tauri",
    loading: false,
    busy: "idle",
    error: null,
    errorCode: null,
    errorStatus: null,
    events: [],
    turns: [],
    lastDispatch: null,
    pttPressed: false,
    ...overrides,
  };
}

export function providerView(overrides: Partial<ProviderConfigView> = {}): ProviderConfigView {
  return {
    path: "/Users/alice/.config/goldendive/config.json",
    exists: true,
    state: "ok",
    providers: [
      {
        name: "openai",
        baseUrl: "https://api.openai.com/v1",
        model: "gpt-4o-mini-transcribe",
        apiKeyEnv: "OPENAI_API_KEY",
        keyPresent: true,
      },
    ],
    selectedProvider: "openai",
    error: null,
    note: "env var names only",
    simulated: false,
    ...overrides,
  };
}

export function tauriBridge(overrides: Partial<DesktopBridge> = {}): DesktopBridge {
  return { ...mockBridge, kind: "tauri", ...overrides } as DesktopBridge;
}
