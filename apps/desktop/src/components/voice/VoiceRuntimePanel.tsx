import { useProviderConfig } from "../../hooks/useProviderConfig";
import { useVoice } from "../../hooks/useVoice";
import { VoiceRuntimeView } from "./VoiceRuntimeView";

export function VoiceRuntimePanel({ className }: { className?: string }) {
  const voice = useVoice();
  const provider = useProviderConfig();
  return (
    <VoiceRuntimeView
      state={voice}
      provider={provider.view}
      onStart={voice.start}
      onStop={voice.stop}
      onCancel={voice.cancel}
      onPtt={voice.ptt}
      onSpeak={voice.speak}
      onRefresh={voice.refresh}
      onClearEvents={voice.clearEvents}
      onDismissError={voice.dismissError}
      className={className}
    />
  );
}
