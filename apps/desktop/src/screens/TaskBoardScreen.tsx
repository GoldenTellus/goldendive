import type { DesktopSettings } from "../lib/settings";
import type { SessionPanelState } from "../lib/session";
import { useSession } from "../hooks/useSession";
import { TaskBoardPanel } from "../components/tasks/TaskBoardPanel";
import { OutputCardPanel } from "../components/tasks/OutputCardPanel";
import { SessionRunPanelView } from "../components/session/SessionRunPanelView";

export interface TaskBoardScreenProps {
  settings: DesktopSettings;
  onUpdateSettings: (next: DesktopSettings) => void;
  /** Test/preview override; production uses the live session hook. */
  session?: SessionPanelState;
}

export function TaskBoardScreen({ settings, onUpdateSettings, session: override }: TaskBoardScreenProps) {
  const live = useSession();
  const session: SessionPanelState = override ?? live;
  return (
    <div className="gd-grid">
      <SessionRunPanelView
        state={session}
        onSubmit={override ? () => {} : live.submit}
        onApprove={override ? () => {} : live.approve}
        onStop={override ? () => {} : live.stop}
        className="gd-grid-wide"
      />
      <TaskBoardPanel session={session} />
      <OutputCardPanel settings={settings} onChange={onUpdateSettings} session={session} />
    </div>
  );
}
