import type { BackendSnapshot } from "../../hooks/useBackend";
import type { OnboardingState } from "../../lib/onboarding";
import type { ScreenId } from "../../lib/screens";
import type { DesktopSettings } from "../../lib/settings";

export interface SettingsPanelProps {
  settings: DesktopSettings;
  onChange: (next: DesktopSettings) => void;
  onboarding: OnboardingState;
  backend: BackendSnapshot;
  onNavigate: (screen: ScreenId) => void;
}
