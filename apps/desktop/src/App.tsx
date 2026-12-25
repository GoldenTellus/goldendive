import { useCallback, useMemo, useState } from "react";
import { useBackend } from "./hooks/useBackend";
import { SCREENS, SCREEN_GROUPS, screenDef, type ScreenId } from "./lib/screens";
import { SCREEN_ICONS } from "./components/icons";
import { Notice, StatusPill } from "./components/ui";
import { createMemoryStorage, getBrowserStorage } from "./lib/storage";
import { loadOnboarding, saveOnboarding } from "./lib/onboardingStore";
import { evaluateConsent, onboardingProgress, type OnboardingState } from "./lib/onboarding";
import { loadSettings, saveSettings, type DesktopSettings } from "./lib/settings";
import { HomeScreen } from "./screens/HomeScreen";
import { TaskBoardScreen } from "./screens/TaskBoardScreen";
import { HistoryScreen } from "./screens/HistoryScreen";
import { SettingsScreen } from "./screens/SettingsScreen";
import { OnboardingScreen } from "./screens/OnboardingScreen";
import { PointOverlayScreen } from "./screens/PointOverlayScreen";
import { AboutScreen } from "./screens/AboutScreen";
import { PanelWindowScreen } from "./screens/PanelWindowScreen";
import { currentPanelRoute } from "./lib/panelWindows";

export function App() {
  const panel = useMemo(() => currentPanelRoute(), []);
  if (panel) return <PanelWindowScreen panel={panel} />;
  return <Shell />;
}

function Shell() {
  const storage = useMemo(() => getBrowserStorage() ?? createMemoryStorage(), []);
  const initialOnboarding = useMemo(() => loadOnboarding(storage), [storage]);
  const [onboarding, setOnboarding] = useState<OnboardingState>(initialOnboarding.state);
  const [resumeNotice] = useState(() => initialOnboarding.restored);
  const [settings, setSettings] = useState<DesktopSettings>(() => loadSettings(storage));
  const [screen, setScreen] = useState<ScreenId>("home");
  const backend = useBackend();

  const applySettings = useCallback(
    (next: DesktopSettings) => {
      setSettings(next);
      saveSettings(next, storage);
    },
    [storage],
  );

  const applyOnboarding = useCallback(
    (next: OnboardingState) => {
      setOnboarding(next);
      saveOnboarding(next, storage);
    },
    [storage],
  );

  const navigate = useCallback((next: ScreenId) => setScreen(next), []);
  const def = screenDef(screen);
  const consent = evaluateConsent(onboarding);
  const progress = onboardingProgress(onboarding);
  const sourceTone = backend.source === "mock" ? "warn" : "info";
  const sourceLabel =
    backend.source === "mock"
      ? "Web preview · mock"
      : backend.status.liveProbe
        ? "Tauri · live probes"
        : "Tauri backend";

  return (
    <div className="gd-app">
      <aside className="gd-sidebar" aria-label="Primary navigation">
        <div className="gd-brand">
          <div className="gd-brand-mark" aria-hidden="true">
            g
          </div>
          <div>
            <div className="gd-brand-name">goldendive</div>
            <div className="gd-brand-sub">macOS shell · 1.0</div>
          </div>
        </div>

        <nav aria-label="Screens" className="gd-stack" style={{ gap: 12 }}>
          {SCREEN_GROUPS.map((group) => (
            <div key={group.id} className="gd-nav-group" role="group" aria-label={group.label}>
              <div className="gd-nav-group-label">{group.label}</div>
              {SCREENS.filter((item) => item.group === group.id).map((item) => (
                <button
                  key={item.id}
                  type="button"
                  className="gd-nav-item"
                  aria-current={screen === item.id ? "page" : undefined}
                  onClick={() => navigate(item.id)}
                >
                  <span className="gd-nav-icon">{SCREEN_ICONS[item.id]}</span>
                  <span className="gd-nav-label">{item.label}</span>
                  {item.id === "onboarding" && !progress.completed ? <span className="gd-nav-dot" aria-label="onboarding incomplete" /> : null}
                </button>
              ))}
            </div>
          ))}
        </nav>

        <div className="gd-sidebar-footer">
          <StatusPill tone={sourceTone}>{sourceLabel}</StatusPill>
          <StatusPill tone={consent.valid ? "ok" : "bad"}>
            {consent.valid ? "consent recorded" : "consent required"}
          </StatusPill>
          <div>
            v{backend.version.version} · {progress.seenCount}/{progress.totalSteps} onboarding
          </div>
        </div>
      </aside>

      <main className="gd-main">
        <header className="gd-topbar">
          <div>
            <h1 className="gd-page-title">{def.label}</h1>
            <div className="gd-page-subtitle">{def.subtitle}</div>
          </div>
          <div className="gd-topbar-badges">
            <StatusPill tone={sourceTone}>{sourceLabel}</StatusPill>
            {backend.source === "mock" ? (
              <StatusPill tone="warn">status/helper/relay mock</StatusPill>
            ) : backend.status.liveProbe ? (
              <StatusPill tone="info">helper/relay live probes</StatusPill>
            ) : null}
            <StatusPill tone={consent.valid ? "ok" : "bad"}>
              {consent.valid ? "consent valid" : "sessions & frames blocked"}
            </StatusPill>
            {progress.completed ? <StatusPill tone="ok">onboarding complete</StatusPill> : null}
          </div>
        </header>

        {backend.error ? (
          <div style={{ marginBottom: 12 }}>
            <Notice tone="warn">Backend bridge warning: {backend.error}</Notice>
          </div>
        ) : null}

        {screen === "home" ? (
          <HomeScreen
            backend={backend}
            onboarding={onboarding}
            settings={settings}
            onUpdateSettings={applySettings}
            onNavigate={navigate}
            resumeNotice={resumeNotice}
          />
        ) : null}
        {screen === "tasks" ? <TaskBoardScreen settings={settings} onUpdateSettings={applySettings} /> : null}
        {screen === "history" ? <HistoryScreen /> : null}
        {screen === "settings" ? (
          <SettingsScreen
            settings={settings}
            onChange={applySettings}
            onboarding={onboarding}
            backend={backend}
            onNavigate={navigate}
            resumeNotice={resumeNotice}
          />
        ) : null}
        {screen === "onboarding" ? (
          <OnboardingScreen
            onboarding={onboarding}
            onOnboardingChange={applyOnboarding}
            backend={backend}
            resumeNotice={resumeNotice}
          />
        ) : null}
        {screen === "point" ? (
          <PointOverlayScreen settings={settings} onUpdateSettings={applySettings} />
        ) : null}
        {screen === "about" ? <AboutScreen backend={backend} onboarding={onboarding} onNavigate={navigate} /> : null}
      </main>
    </div>
  );
}
