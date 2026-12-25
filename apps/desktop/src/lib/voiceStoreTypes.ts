// Shared state/snapshot/store shapes for useVoice and the framework-free store.

import type { BridgeSource } from "./bridgeTypes";
import type {
  VoiceBusy,
  VoiceEventView,
  VoiceStartRequest,
  VoiceStatusView,
} from "./voiceRuntime";

export interface VoiceState {
  status: VoiceStatusView;
  source: BridgeSource;
  loading: boolean;
  busy: VoiceBusy;
  error: string | null;
  errorCode: string | null;
  errorStatus: number | null;
  events: VoiceEventView[];
  pttPressed: boolean;
}

export interface VoiceSnapshot extends VoiceState {
  refresh: () => Promise<void>;
  start: (input?: VoiceStartRequest) => Promise<boolean>;
  stop: () => Promise<boolean>;
  cancel: () => Promise<boolean>;
  ptt: (pressed: boolean) => Promise<boolean>;
  speak: (text: string) => Promise<boolean>;
  clearEvents: () => void;
  dismissError: () => void;
}

export interface VoiceStore {
  getState: () => VoiceState;
  subscribe: (listener: () => void) => () => void;
  connect: () => Promise<void>;
  dispose: () => void;
  refresh: () => Promise<void>;
  start: (input?: VoiceStartRequest) => Promise<boolean>;
  stop: () => Promise<boolean>;
  cancel: () => Promise<boolean>;
  ptt: (pressed: boolean) => Promise<boolean>;
  speak: (text: string) => Promise<boolean>;
  clearEvents: () => void;
  dismissError: () => void;
}

export interface VoiceStoreOptions {
  pollIntervalMs?: number;
  eventLimit?: number;
  now?: () => number;
}

