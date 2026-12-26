import { Button } from "glisse";
import type { BackendSnapshot } from "../../hooks/useBackend";
import type { OnboardingState } from "../../lib/onboarding";
import { evaluateConsent, onboardingProgress, sessionGate } from "../../lib/onboarding";
import type { ScreenId } from "../../lib/screens";
import { helperPillTone, relayPillTone } from "../../lib/bridge";
import { Card, FieldValue, Notice, Row, StatusPill } from "../ui";
import { useI18n } from "../../hooks/useI18n";

export interface StatusSummaryProps {
  backend: BackendSnapshot;
  onboarding: OnboardingState;
  resumeNotice: boolean;
  onNavigate: (screen: ScreenId) => void;
}

export function StatusSummary({ backend, onboarding, resumeNotice, onNavigate }: StatusSummaryProps) {
  const { t } = useI18n();
  const consent = evaluateConsent(onboarding);
  const gate = sessionGate(onboarding);
  const progress = onboardingProgress(onboarding);
  const recipients = consent.recipients;
  const isMock = backend.source === "mock";
  const backendLabel = isMock
    ? t("common.webPreviewUnavailable")
    : backend.status.liveProbe
      ? t("common.tauriBackendLive")
      : t("common.tauriBackend");
  const consentTone = consent.valid ? "ok" : "bad";

  return (
    <Card
      title={t("home.readinessTitle")}
      subtitle={t("home.readinessSubtitle")}
      testId="status-summary"
      badge={<StatusPill tone={consentTone}>{consent.valid ? t("home.consentRecordedTitle") : t("home.consentRequiredTitle")}</StatusPill>}
    >
      <div className="gd-stack">
        {resumeNotice && !progress.completed ? (
          <Notice tone="info">{t("home.resumed")}</Notice>
        ) : null}

        {!progress.completed ? (
          <Notice tone={consent.valid ? "warn" : "bad"}>
            {t("home.incomplete", {
              step: Math.min(progress.seenCount + 1, progress.totalSteps),
              total: progress.totalSteps,
            })}
            {!consent.valid ? t("home.incompleteConsent") : t("home.incompleteConsentRecorded")}{" "}
            <Button size="sm" variant="glass" onClick={() => onNavigate("onboarding")}>
              {progress.resumeNeeded ? t("home.resumeOnboarding") : t("home.startOnboarding")}
            </Button>
          </Notice>
        ) : null}

        {backend.error ? <Notice tone="warn">{t("app.backendWarning", { error: backend.error })}</Notice> : null}

        <div className="gd-three-grid" aria-label={t("home.threeQ")}>
          <FieldValue
            label={t("home.q1")}
            testId="three-q-app"
            value={
              <>
                <div>
                  {t("home.targetApp")} <strong>{t("home.targetNone")}</strong> {t("home.targetHint")}
                </div>
                <div>
                  {t("home.recipients")}{" "}
                  <strong>{recipients.length > 0 ? recipients.join(", ") : t("home.recipientsNone")}</strong>
                </div>
              </>
            }
          />
          <FieldValue
            label={t("home.q2")}
            testId="three-q-action"
            value={
              <>
                <div>{t("home.actionNone")}</div>
                <div>{t("home.micIdle")}</div>
              </>
            }
          />
          <FieldValue
            label={t("home.q3")}
            testId="three-q-stop"
            value={
              <>
                <div>{t("home.escSingle")}</div>
                <div>{t("home.escDouble")}</div>
                <div>{t("home.confirmDeny")}</div>
              </>
            }
          />
        </div>

        <div className="gd-kv-grid">
          <FieldValue label={t("home.appVersion")} value={`${backend.status.appName} ${backend.version.version}`} />
          <FieldValue label={t("home.backendSource")} value={backendLabel} testId="backend-source" />
          <FieldValue
            label={t("home.buildProfile")}
            value={`${backend.version.buildProfile} · ${backend.status.platform}/${backend.status.arch}`}
          />
          <FieldValue label={t("home.backendWiring")} value={backend.status.backendWiring} />
        </div>

        <Row
          label={t("home.helperHealth")}
          hint={backend.helper.detail}
        >
          <StatusPill tone={helperPillTone(backend.helper.state)}>{backend.helper.state}</StatusPill>
          {backend.helper.code !== "ok" && backend.helper.code !== "mock" ? (
            <StatusPill tone="neutral">{backend.helper.code}</StatusPill>
          ) : null}
          {backend.helper.simulated ? (
            <StatusPill tone="neutral">{t("common.stubMock")}</StatusPill>
          ) : backend.helper.liveProbe ? (
            <StatusPill tone="info">{t("common.liveProbe")}</StatusPill>
          ) : null}
        </Row>
        <Row label={t("home.relayState")} hint={backend.relay.detail}>
          <StatusPill tone={relayPillTone(backend.relay.state)}>{backend.relay.state}</StatusPill>
          {backend.relay.code !== "ok" && backend.relay.code !== "mock" ? (
            <StatusPill tone="neutral">{backend.relay.code}</StatusPill>
          ) : null}
          {backend.relay.simulated ? (
            <StatusPill tone="neutral">{t("common.stubMock")}</StatusPill>
          ) : backend.relay.liveProbe ? (
            <StatusPill tone="info">{t("common.liveProbe")}</StatusPill>
          ) : null}
        </Row>
        {backend.relay.available && backend.relay.safety ? (
          <div className="gd-button-row" aria-label="Relay live probe details">
            <StatusPill tone={backend.relay.safety.highRisk ? "warn" : "neutral"}>
              relay highRisk={String(backend.relay.safety.highRisk)}
            </StatusPill>
            <StatusPill tone={backend.relay.safety.requireConfirmation ? "info" : "neutral"}>
              requireConfirmation={String(backend.relay.safety.requireConfirmation)}
            </StatusPill>
            {backend.relay.bridge ? (
              <StatusPill tone={backend.relay.bridge.ready ? "ok" : "warn"}>
                bridge {backend.relay.bridge.kind} ready={String(backend.relay.bridge.ready)}
              </StatusPill>
            ) : null}
            {backend.relay.taps ? (
              <StatusPill tone={backend.relay.taps.complete ? "ok" : "warn"}>
                taps complete={String(backend.relay.taps.complete)}
              </StatusPill>
            ) : null}
            {backend.relay.counters ? (
              <StatusPill tone="neutral">
                counters relayed={backend.relay.counters.relayed}/{backend.relay.counters.events}
              </StatusPill>
            ) : null}
          </div>
        ) : null}
        <Row label={t("home.backendSession")} hint={backend.status.session.detail}>
          <StatusPill
            tone={
              backend.status.session.state === "ready"
                ? "ok"
                : backend.status.session.state === "blocked"
                  ? "warn"
                  : "neutral"
            }
          >
            {backend.status.session.state}
          </StatusPill>
          {backend.status.session.simulated ? <StatusPill tone="neutral">{t("common.stubMock")}</StatusPill> : null}
          <StatusPill tone="info">{t("home.sessionStatusWired")}</StatusPill>
        </Row>
        <Row
          label={t("home.consentGate")}
          hint="Consent is enforced by the Rust session/voice gate (consent.json) and the UI gate; the session service still requires a reachable helper and runs dry-run by default. Rust SafetyGate stays authoritative for confirmations and drive consent."
        >
          <StatusPill tone={gate.sessionAllowed ? "ok" : "bad"}>
            {gate.sessionAllowed ? t("home.sessionAllowed") : t("home.sessionBlocked")}
          </StatusPill>
          <StatusPill tone={gate.frameCaptureAllowed ? "ok" : "bad"}>
            {gate.frameCaptureAllowed ? t("home.framesAllowed") : t("home.zeroFrames")}
          </StatusPill>
          <StatusPill tone="neutral">{consent.reason}</StatusPill>
        </Row>
        <div className="gd-notice">
          Consent:{" "}
          {consent.valid
            ? t("home.consentLineRecorded", { count: consent.recipients.length || "0 external" })
            : t("home.consentLineMissing", { reason: consent.reason })}
          . {t("home.consentLineSuffix")}
        </div>
      </div>
    </Card>
  );
}
