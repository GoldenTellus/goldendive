// Shared state/snapshot/store shapes for useVoice and the framework-free store.

import type { BridgeSource } from "./bridgeTypes";
import type {
  VoiceBusy,
  VoiceDispatchMode,
  VoiceDispatchView,
  VoiceEventView,
  VoiceStartRequest,
  VoiceStatusView,
  VoiceTurnView,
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
  /** Bounded, redacted finalized turns collected after polling. */
  turns: VoiceTurnView[];
  /** Last dispatch response (task views or per-turn structured errors). */
  lastDispatch: VoiceDispatchView | null;
  pttPressed: boolean;
}

export interface VoiceSnapshot extends VoiceState {
  refresh: () => Promise<void>;
  start: (input?: VoiceStartRequest) => Promise<boolean>;
  stop: () => Promise<boolean>;
  cancel: () => Promise<boolean>;
  ptt: (pressed: boolean) => Promise<boolean>;
  speak: (text: string) => Promise<boolean>;
  collectTurns: () => Promise<boolean>;
  dispatchTurns: (
    turnIds: number[],
    mode?: VoiceDispatchMode,
    apps?: string[],
  ) => Promise<boolean>;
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
  collectTurns: () => Promise<boolean>;
  dispatchTurns: (
    turnIds: number[],
    mode?: VoiceDispatchMode,
    apps?: string[],
  ) => Promise<boolean>;
  clearEvents: () => void;
  dismissError: () => void;
}

export interface VoiceStoreOptions {
  pollIntervalMs?: number;
  eventLimit?: number;
  turnLimit?: number;
  now?: () => number;
}

