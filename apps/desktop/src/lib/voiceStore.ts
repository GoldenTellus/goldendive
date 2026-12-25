// Framework-free voice store used by useVoice. Holds bounded events, polls
// voice_poll only while the session is running and never fakes success.

import type { BridgeData, BridgeSource, DesktopBridge } from "./bridgeTypes";
import {
  VOICE_EVENT_LIMIT,
  VOICE_POLL_INTERVAL_MS,
  VOICE_TURN_LIMIT,
  appendVoiceEvents,
  createLoadingVoiceStatus,
  createMockVoiceStatus,
  createVoiceEchoGuard,
  isVoiceDispatchMode,
  isVoiceRunning,
  mergeVoiceTurns,
  validateVoiceSpeakText,
  type VoiceBusy,
  type VoiceDispatchMode,
  type VoiceOutcomeView,
  type VoiceStartRequest,
  type VoiceTurnView,
} from "./voiceRuntime";
import type { VoiceSnapshot, VoiceState, VoiceStore, VoiceStoreOptions } from "./voiceStoreTypes";

export type { VoiceSnapshot, VoiceState, VoiceStore, VoiceStoreOptions } from "./voiceStoreTypes";

export function createVoiceStore(
  bridge: DesktopBridge,
  options: VoiceStoreOptions = {},
): VoiceStore {
  const pollIntervalMs = options.pollIntervalMs ?? VOICE_POLL_INTERVAL_MS;
  const eventLimit = options.eventLimit ?? VOICE_EVENT_LIMIT;
  const turnLimit = options.turnLimit ?? VOICE_TURN_LIMIT;
  const now = options.now ?? (() => Date.now());
  const initialSource: BridgeSource = bridge.kind;
  let state: VoiceState = {
    status: initialSource === "tauri" ? createLoadingVoiceStatus() : createMockVoiceStatus(),
    source: initialSource,
    loading: initialSource === "tauri",
    busy: "idle",
    error: null,
    errorCode: null,
    errorStatus: null,
    events: [],
    turns: [],
    lastDispatch: null,
    pttPressed: false,
  };
  const listeners = new Set<() => void>();
  const echoGuard = createVoiceEchoGuard(now);
  let disposed = true;
  let generation = 0;
  let unlisten: (() => void) | undefined;
  let pollTimer: ReturnType<typeof setInterval> | null = null;
  let pollInFlight = false;
  let collectInFlight = false;

  function getState(): VoiceState {
    return state;
  }

  function subscribe(listener: () => void): () => void {
    listeners.add(listener);
    return () => {
      listeners.delete(listener);
    };
  }

  function emit(): void {
    for (const listener of listeners) listener();
  }

  function outcomePatch(
    outcome: VoiceOutcomeView,
    previous: VoiceState,
    replaceEvents: boolean,
  ): Partial<VoiceState> {
    const accepted = echoGuard.accept(outcome.events);
    const base = replaceEvents ? [] : previous.events;
    return {
      status: outcome.status,
      loading: false,
      events: appendVoiceEvents(base, accepted, eventLimit),
    };
  }

  function stopPolling(): void {
    if (pollTimer !== null) {
      clearInterval(pollTimer);
      pollTimer = null;
    }
  }

  function syncPolling(): void {
    const shouldPoll =
      !disposed && state.source === "tauri" && isVoiceRunning(state.status);
    if (!shouldPoll) {
      stopPolling();
      return;
    }
    if (pollTimer === null) {
      pollTimer = setInterval(() => {
        void pollOnce();
      }, pollIntervalMs);
    }
  }

  function setState(patch: Partial<VoiceState> | ((previous: VoiceState) => Partial<VoiceState>)): void {
    const resolved = typeof patch === "function" ? patch(state) : patch;
    state = { ...state, ...resolved };
    emit();
    syncPolling();
  }

  function errorPatch(result: BridgeData<unknown>): Partial<VoiceState> {
    return {
      source: result.source,
      error: result.error ?? "voice command failed",
      errorCode: result.errorCode ?? "ipc_error",
      errorStatus: result.errorStatus ?? null,
    };
  }

  async function collectTurnsInternal(gen: number): Promise<boolean> {
    if (disposed || collectInFlight) return false;
    collectInFlight = true;
    try {
      const result = await bridge.voiceTakeTurns();
      if (disposed || gen !== generation) return false;
      if (result.error) {
        setState(errorPatch(result));
        return false;
      }
      setState((previous) => ({
        source: result.source,
        turns: mergeVoiceTurns(previous.turns, result.data, turnLimit),
      }));
      return true;
    } finally {
      collectInFlight = false;
    }
  }

  async function pollOnce(): Promise<void> {
    if (disposed || pollInFlight) return;
    const gen = generation;
    pollInFlight = true;
    try {
      const result = await bridge.voicePoll();
      if (disposed || gen !== generation) return;
      if (result.error) {
        setState({
          ...errorPatch(result),
          status: result.data.status,
          loading: false,
        });
        return;
      }
      setState((previous) => outcomePatch(result.data, previous, false));
      if (result.data.status.pendingTurns > 0) {
        await collectTurnsInternal(gen);
      }
    } finally {
      pollInFlight = false;
    }
  }

  async function refreshInternal(gen: number, clearError: boolean): Promise<void> {
    const result = await bridge.voiceStatus();
    if (disposed || gen !== generation) return;
    const patch: Partial<VoiceState> = {
      loading: false,
      source: result.source,
      status: result.data,
    };
    if (result.error) {
      Object.assign(patch, errorPatch(result));
    } else if (clearError) {
      patch.error = null;
      patch.errorCode = null;
      patch.errorStatus = null;
    }
    setState(patch);
    if (!result.error && result.data.pendingTurns > 0) {
      await collectTurnsInternal(gen);
    }
  }

  async function refresh(): Promise<void> {
    if (disposed) return;
    await refreshInternal(generation, true);
  }

  async function connect(): Promise<void> {
    generation += 1;
    const gen = generation;
    disposed = false;
    const un = await bridge.subscribeVoiceEvent((event) => {
      if (disposed || gen !== generation) return;
      const accepted = echoGuard.accept([event]);
      if (accepted.length === 0) return;
      setState((previous) => ({
        events: appendVoiceEvents(previous.events, accepted, eventLimit),
      }));
    });
    if (disposed || gen !== generation) {
      un();
      return;
    }
    unlisten = un;
    await refreshInternal(gen, true);
  }

  function dispose(): void {
    disposed = true;
    generation += 1;
    stopPolling();
    unlisten?.();
    unlisten = undefined;
  }

  async function runAction<T>(
    busy: VoiceBusy,
    work: () => Promise<BridgeData<T>>,
    apply: (data: T, previous: VoiceState) => Partial<VoiceState>,
  ): Promise<boolean> {
    if (disposed) return false;
    const gen = generation;
    setState({ busy, error: null, errorCode: null, errorStatus: null });
    const result = await work();
    if (disposed || gen !== generation) return false;
    if (result.error) {
      setState({
        ...errorPatch(result),
        busy: "idle",
        ...(busy === "ptt" ? { pttPressed: false } : {}),
      });
      return false;
    }
    setState((previous) => ({
      busy: "idle",
      source: result.source,
      error: null,
      errorCode: null,
      errorStatus: null,
      ...apply(result.data, previous),
    }));
    return true;
  }

  async function start(input?: VoiceStartRequest): Promise<boolean> {
    const ok = await runAction(
      "starting",
      () => bridge.voiceStart(input),
      (outcome, previous) => ({
        ...outcomePatch(outcome, previous, true),
        turns: [],
        lastDispatch: null,
        pttPressed: false,
      }),
    );
    if (ok && state.status.pendingTurns > 0) {
      await collectTurnsInternal(generation);
    }
    return ok;
  }

  function stop(): Promise<boolean> {
    return runAction(
      "stopping",
      () => bridge.voiceStop(),
      (outcome, previous) => ({ ...outcomePatch(outcome, previous, false), pttPressed: false }),
    );
  }

  function cancel(): Promise<boolean> {
    return runAction(
      "cancelling",
      () => bridge.voiceCancel(),
      (outcome, previous) => ({ ...outcomePatch(outcome, previous, false), pttPressed: false }),
    );
  }

  function ptt(pressed: boolean): Promise<boolean> {
    return runAction(
      "ptt",
      () => bridge.voicePtt(pressed),
      (outcome, previous) => ({
        ...outcomePatch(outcome, previous, false),
        pttPressed: pressed,
      }),
    );
  }

  function speak(text: string): Promise<boolean> {
    const invalid = validateVoiceSpeakText(text);
    if (invalid) {
      setState({ error: invalid, errorCode: "invalid_args", errorStatus: 400 });
      return Promise.resolve(false);
    }
    if (disposed) return Promise.resolve(false);
    return runAction(
      "speaking",
      () => bridge.voiceSpeak(text.trim()),
      (outcome, previous) => outcomePatch(outcome, previous, false),
    );
  }

  async function collectTurns(): Promise<boolean> {
    if (disposed) return false;
    return collectTurnsInternal(generation);
  }

  function dispatchTurns(
    turnIds: number[],
    mode: VoiceDispatchMode = "dry-run",
    apps?: string[],
  ): Promise<boolean> {
    if (!isVoiceDispatchMode(mode)) {
      setState({
        error: `unsupported voice dispatch mode: ${mode}`,
        errorCode: "invalid_args",
        errorStatus: 400,
      });
      return Promise.resolve(false);
    }
    const unique = [...new Set(turnIds)];
    if (unique.length === 0) {
      setState({
        error: "no finalized voice turn selected",
        errorCode: "invalid_args",
        errorStatus: 400,
      });
      return Promise.resolve(false);
    }
    if (disposed) return Promise.resolve(false);
    return runAction(
      "dispatching",
      () => bridge.voiceDispatchTurns(mode, apps, unique),
      (view, previous) => {
        const dispatched = new Set(
          view.turns.filter((turn) => turn.task !== null).map((turn) => turn.utteranceId),
        );
        return {
          lastDispatch: view,
          turns: previous.turns.filter((turn) => !dispatched.has(turn.utteranceId)),
        };
      },
    );
  }

  function clearEvents(): void {
    echoGuard.clear();
    setState({ events: [] });
  }

  function dismissError(): void {
    setState({ error: null, errorCode: null, errorStatus: null });
  }

  return {
    getState,
    subscribe,
    connect,
    dispose,
    refresh,
    start,
    stop,
    cancel,
    ptt,
    speak,
    collectTurns,
    dispatchTurns,
    clearEvents,
    dismissError,
  };
}
