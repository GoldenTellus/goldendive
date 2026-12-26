import { useCallback, useEffect, useMemo, useState } from "react";
import { Button } from "glisse";
import { useBackend } from "./hooks/useBackend";
import { I18nProvider, translateFor } from "./hooks/useI18n";
import { SCREENS, SCREEN_GROUPS, type ScreenId } from "./lib/screens";
import { SCREEN_ICONS } from "./components/icons";
import { Notice, StatusPill } from "./components/ui";
import { createMemoryStorage, getBrowserStorage } from "./lib/storage";
import { loadOnboarding, saveOnboarding } from "./lib/onboardingStore";
import { acknowledgeConsent, evaluateConsent, onboardingProgress, type OnboardingState } from "./lib/onboarding";
import { createBridge } from "./lib/bridge";
import { backendConsentMismatch, type ConsentStatusView } from "./lib/consent";
import { loadSettings, saveSettings, type DesktopSettings } from "./lib/settings";
import { applyDocumentLocale, resolveLocale, type MessageKey } from "./lib/i18n";
import { applyTheme, resolveTheme, watchSystemTheme } from "./lib/theme";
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
  if (panel) {
    const locale = resolveLocale(loadSettings(getBrowserStorage()).locale);
    return (
      <I18nProvider locale={locale}>
        <PanelWindowScreen panel={panel} />
      </I18nProvider>
    );
  }
  return <Shell />;
}

function Shell() {
  const storage = useMemo(() => getBrowserStorage() ?? createMemoryStorage(), []);
  const initialOnboarding = useMemo(() => loadOnboarding(storage), [storage]);
  const [onboarding, setOnboarding] = useState<OnboardingState>(initialOnboarding.state);
  const [resumeNotice] = useState(() => initialOnboarding.restored);
  const [settings, setSettings] = useState<DesktopSettings>(() => loadSettings(storage));
  const [screen, setScreen] = useState<ScreenId>("home");
  const [consentBackend, setConsentBackend] = useState<ConsentStatusView | null>(null);
  const [consentBusy, setConsentBusy] = useState(false);
  const [consentSyncError, setConsentSyncError] = useState<string | null>(null);
  const backend = useBackend();
  const locale = resolveLocale(settings.locale);
  const tr = useMemo(() => translateFor(locale), [locale]);

  useEffect(() => {
    applyDocumentLocale(locale);
  }, [locale]);

  useEffect(() => {
    const apply = () => applyTheme(resolveTheme(settings.theme));
    apply();
    if (settings.theme !== "system") return;
    return watchSystemTheme(() => apply());
  }, [settings.theme]);

  useEffect(() => {
    let cancelled = false;
    void createBridge()
      .getConsentStatus()
      .then((result) => {
        if (!cancelled) setConsentBackend(result.data);
      });
    return () => {
      cancelled = true;
    };
  }, [onboarding.consent]);

  const applySettings = useCallback(
    (next: DesktopSettings) => {
      setSettings(next);
      saveSettings(next, storage);
    },
    [storage],
  );

  const applyOnboarding = useCallback(
    (next: OnboardingState) => {
      // Recipient/model changes invalidate local consent; revoke the backend
      // record too so a stale acknowledgement cannot authorize submissions.
      if (!evaluateConsent(next).valid && onboarding.consent) {
        void createBridge()
          .revokeConsent()
          .then((result) => {
            setConsentBackend(result.data);
            setConsentSyncError(
              result.source === "tauri" && result.error ? result.error : null,
            );
          });
      }
      setOnboarding(next);
      saveOnboarding(next, storage);
    },
    [onboarding, storage],
  );

  const navigate = useCallback((next: ScreenId) => setScreen(next), []);
  const consent = evaluateConsent(onboarding);
  const progress = onboardingProgress(onboarding);
  const consentBackendMismatch = backendConsentMismatch(
    consent.valid,
    onboarding.consent !== null,
    consentBackend,
  );

  const syncBackendConsent = useCallback(async () => {
    if (consentBusy || !onboarding.consent) return;
    setConsentBusy(true);
    const result = await createBridge().recordConsent(
      onboarding.consent.recipients,
      onboarding.consent.disclosureVersion,
    );
    setConsentBusy(false);
    setConsentBackend(result.data);
    if (result.source === "tauri" && (result.error || !result.data.valid)) {
      setConsentSyncError(result.error ?? result.data.error ?? "backend rejected consent");
      return;
    }
    setConsentSyncError(null);
    applyOnboarding(acknowledgeConsent(onboarding));
  }, [applyOnboarding, consentBusy, onboarding]);
  const sourceTone = backend.source === "mock" ? "warn" : "info";
  const sourceLabel =
    backend.source === "mock"
      ? tr("app.sourceMock")
      : backend.status.liveProbe
        ? tr("app.sourceLive")
        : tr("app.sourceTauri");
  const screenLabel = tr(`screen.${screen}.label` as MessageKey);
  const screenSubtitle = tr(`screen.${screen}.subtitle` as MessageKey);

  return (
    <I18nProvider locale={locale}>
      <div className="gd-app">
        <a className="gd-skip-link" href="#gd-main">
          {tr("app.skipMain")}
        </a>
        <aside className="gd-sidebar" aria-label={tr("app.primaryNav")}>
          <div className="gd-brand">
            <div className="gd-brand-mark" aria-hidden="true">
              g
            </div>
            <div>
              <div className="gd-brand-name">goldendive</div>
              <div className="gd-brand-sub">{tr("app.brandSub")}</div>
            </div>
          </div>

          <nav aria-label={tr("app.screensNav")} className="gd-stack" style={{ gap: 12 }}>
            {SCREEN_GROUPS.map((group) => {
              const groupLabel = tr(`nav.${group.id}` as MessageKey);
              return (
                <div key={group.id} className="gd-nav-group" role="group" aria-label={groupLabel}>
                  <div className="gd-nav-group-label">{groupLabel}</div>
                  {SCREENS.filter((item) => item.group === group.id).map((item) => (
                    <button
                      key={item.id}
                      type="button"
                      className="gd-nav-item"
                      aria-current={screen === item.id ? "page" : undefined}
                      onClick={() => navigate(item.id)}
                    >
                      <span className="gd-nav-icon">{SCREEN_ICONS[item.id]}</span>
                      <span className="gd-nav-label">{tr(`screen.${item.id}.label` as MessageKey)}</span>
                      {item.id === "onboarding" && !progress.completed ? (
                        <span className="gd-nav-dot" aria-label={tr("app.onboardingIncomplete")} />
                      ) : null}
                    </button>
                  ))}
                </div>
              );
            })}
          </nav>

          <div className="gd-sidebar-footer">
            <StatusPill tone={sourceTone}>{sourceLabel}</StatusPill>
            <StatusPill tone={consent.valid ? "ok" : "bad"}>
              {consent.valid ? tr("app.consentRecorded") : tr("app.consentRequired")}
            </StatusPill>
            <div>
              {tr("app.versionLine", {
                version: backend.version.version,
                seen: progress.seenCount,
                total: progress.totalSteps,
              })}
            </div>
          </div>
        </aside>

        <main className="gd-main" id="gd-main" tabIndex={-1}>
          <header className="gd-topbar">
            <div>
              <h1 className="gd-page-title">{screenLabel}</h1>
              <div className="gd-page-subtitle">{screenSubtitle}</div>
            </div>
            <div className="gd-topbar-badges">
              <StatusPill tone={sourceTone}>{sourceLabel}</StatusPill>
              {backend.source === "mock" ? (
                <StatusPill tone="warn">{tr("app.mockStatus")}</StatusPill>
              ) : backend.status.liveProbe ? (
                <StatusPill tone="info">{tr("app.liveProbes")}</StatusPill>
              ) : null}
              <StatusPill tone={consent.valid ? "ok" : "bad"}>
                {consent.valid ? tr("app.consentValid") : tr("app.sessionsBlocked")}
              </StatusPill>
              {progress.completed ? <StatusPill tone="ok">{tr("app.onboardingComplete")}</StatusPill> : null}
            </div>
          </header>

          {consentBackendMismatch ? (
            <div style={{ marginBottom: 12 }}>
              <Notice tone="warn">
                {consentBackend?.error ??
                  "Backend consent is missing or invalid; session and voice commands will refuse until re-recorded."}{" "}
                <Button
                  size="sm"
                  variant="glass"
                  loading={consentBusy}
                  onClick={() => void syncBackendConsent()}
                >
                  {tr("consent.record")}
                </Button>
              </Notice>
            </div>
          ) : consentSyncError ? (
            <div style={{ marginBottom: 12 }}>
              <Notice tone="bad">{consentSyncError}</Notice>
            </div>
          ) : null}

          {backend.error ? (
            <div style={{ marginBottom: 12 }}>
              <Notice tone="warn">{tr("app.backendWarning", { error: backend.error })}</Notice>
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
    </I18nProvider>
  );
}
