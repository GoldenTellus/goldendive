import type { BackendSnapshot } from "../hooks/useBackend";
import type { OnboardingState } from "../lib/onboarding";
import type { DesktopSettings } from "../lib/settings";
import type { ScreenId } from "../lib/screens";
import { StatusSummary } from "../components/home/StatusSummary";
import { HudPanel } from "../components/home/HudPanel";
import { ConfirmCard } from "../components/home/ConfirmCard";
import { EscMatrixPanel } from "../components/home/EscMatrixPanel";
import { SharingPanel } from "../components/home/SharingPanel";
import { NativePanelsPanel } from "../components/panels/NativePanelsPanel";
import { SessionRunPanel } from "../components/session/SessionRunPanel";
import { HelperLifecycleCard } from "../components/helper/HelperLifecyclePanel";
import { useI18n } from "../hooks/useI18n";

export interface HomeScreenProps {
  backend: BackendSnapshot;
  onboarding: OnboardingState;
  settings: DesktopSettings;
  onUpdateSettings: (next: DesktopSettings) => void;
  onNavigate: (screen: ScreenId) => void;
  resumeNotice: boolean;
}

export function HomeScreen({ backend, onboarding, settings, onUpdateSettings, onNavigate, resumeNotice }: HomeScreenProps) {
  const { t } = useI18n();
  const specsSource = backend.source === "tauri" ? t("home.sourceTauriSpecs") : t("home.sourceFrontendMirror");
  return (
    <div className="gd-grid">
      <div className="gd-grid-wide">
        <StatusSummary backend={backend} onboarding={onboarding} resumeNotice={resumeNotice} onNavigate={onNavigate} />
      </div>
      <SessionRunPanel className="gd-grid-wide" />
      <div className="gd-grid-wide">
        <HelperLifecycleCard onChanged={backend.refreshAll} />
      </div>
      <HudPanel />
      <NativePanelsPanel backend={backend} settings={settings} />
      <ConfirmCard defaultSeconds={settings.confirmSeconds} defaultManualOnly={settings.confirmManualOnly} />
      <EscMatrixPanel />
      <SharingPanel
        settings={settings}
        onChange={onUpdateSettings}
        backendSpecs={backend.specs}
        specsSource={specsSource}
      />
    </div>
  );
}
