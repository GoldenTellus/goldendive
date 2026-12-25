import { useEffect, useMemo, useSyncExternalStore } from "react";
import { createBridge, type DesktopBridge } from "../lib/bridge";
import { createVoiceStore } from "../lib/voiceStore";
import type { VoiceSnapshot, VoiceStoreOptions } from "../lib/voiceStoreTypes";

export type { VoiceSnapshot } from "../lib/voiceStoreTypes";

/**
 * React binding for the desktop voice runtime. No auto-start: mounting only
 * reads voice_status, subscribes to voice://event and polls voice_poll while
 * the backend reports running (120–200ms, default 150ms).
 */
export function useVoice(
  overrideBridge?: DesktopBridge,
  options?: VoiceStoreOptions,
): VoiceSnapshot {
  const bridge = useMemo(() => overrideBridge ?? createBridge(), [overrideBridge]);
  const store = useMemo(
    () => createVoiceStore(bridge, options),
    // Options are read once per bridge; callers pass stable values or omit them.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [bridge],
  );
  const state = useSyncExternalStore(store.subscribe, store.getState, store.getState);

  useEffect(() => {
    void store.connect();
    return () => store.dispose();
  }, [store]);

  return useMemo(
    () => ({
      ...state,
      refresh: store.refresh,
      start: store.start,
      stop: store.stop,
      cancel: store.cancel,
      ptt: store.ptt,
      speak: store.speak,
      collectTurns: store.collectTurns,
      dispatchTurns: store.dispatchTurns,
      clearEvents: store.clearEvents,
      dismissError: store.dismissError,
    }),
    [state, store],
  );
}
