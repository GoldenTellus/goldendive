import { useSession } from "../../hooks/useSession";
import { SessionRunPanelView } from "./SessionRunPanelView";

export function SessionRunPanel({ className }: { className?: string }) {
  const session = useSession();
  return (
    <SessionRunPanelView
      state={session}
      onSubmit={session.submit}
      onApprove={session.approve}
      onStop={session.stop}
      className={className}
    />
  );
}
