import type { DesktopSettings } from "../lib/settings";
import { TaskBoardPanel } from "../components/tasks/TaskBoardPanel";
import { OutputCardPanel } from "../components/tasks/OutputCardPanel";

export interface TaskBoardScreenProps {
  settings: DesktopSettings;
  onUpdateSettings: (next: DesktopSettings) => void;
}

export function TaskBoardScreen({ settings, onUpdateSettings }: TaskBoardScreenProps) {
  return (
    <div className="gd-grid">
      <TaskBoardPanel />
      <OutputCardPanel settings={settings} onChange={onUpdateSettings} />
    </div>
  );
}
