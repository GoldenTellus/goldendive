import { Button } from "glisse";
import type { BackendSnapshot } from "../../hooks/useBackend";
import type { OnboardingState } from "../../lib/onboarding";
import { evaluateConsent, onboardingProgress, sessionGate } from "../../lib/onboarding";
import type { ScreenId } from "../../lib/screens";
import { helperPillTone, relayPillTone } from "../../lib/bridge";
import { Card, FieldValue, Notice, Row, StatusPill } from "../ui";

export interface StatusSummaryProps {
  backend: BackendSnapshot;
  onboarding: OnboardingState;
  resumeNotice: boolean;
  onNavigate: (screen: ScreenId) => void;
}

export function StatusSummary({ backend, onboarding, resumeNotice, onNavigate }: StatusSummaryProps) {
  const consent = evaluateConsent(onboarding);
  const gate = sessionGate(onboarding);
  const progress = onboardingProgress(onboarding);
  const recipients = consent.recipients;
  const isMock = backend.source === "mock";
  const backendLabel = isMock
    ? "Web preview mock (Tauri backend unavailable)"
    : backend.status.liveProbe
      ? "Tauri backend · live helper/relay probes"
      : "Tauri backend";
  const consentTone = consent.valid ? "ok" : "bad";

  return (
    <Card
      title="Session readiness"
      subtitle="Ready-state three questions, backend honesty and the consent gate"
      testId="status-summary"
      badge={<StatusPill tone={consentTone}>{consent.valid ? "Consent recorded" : "Consent required"}</StatusPill>}
    >
      <div className="gd-stack">
        {resumeNotice && !progress.completed ? (
          <Notice tone="info">
            Restored onboarding progress from this Mac. Restarting does not imply consent; required gates are
            re-checked and any missing permission is listed on the Permissions &amp; onboarding screen.
          </Notice>
        ) : null}

        {!progress.completed ? (
          <Notice tone={consent.valid ? "warn" : "bad"}>
            Onboarding incomplete — step {Math.min(progress.seenCount + 1, progress.totalSteps)} of {progress.totalSteps}.
            {!consent.valid
              ? " Session creation and screen frame capture are blocked until you explicitly record consent."
              : " Consent is recorded; finish the remaining onboarding steps."}{" "}
            <Button size="sm" variant="glass" onClick={() => onNavigate("onboarding")}>
              {progress.resumeNeeded ? "Resume onboarding" : "Start onboarding"}
            </Button>
          </Notice>
        ) : null}

        {backend.error ? <Notice tone="warn">Backend bridge warning: {backend.error}</Notice> : null}

        <div className="gd-three-grid" aria-label="Ready state three questions">
          <FieldValue
            label="1 · Target app + recipients"
            testId="three-q-app"
            value={
              <>
                <div>
                  Target app: <strong>none</strong> (no active task; submit in Session / Run)
                </div>
                <div>
                  Recipients:{" "}
                  <strong>{recipients.length > 0 ? recipients.join(", ") : "none (local/loopback only)"}</strong>
                </div>
              </>
            }
          />
          <FieldValue
            label="2 · Action + microphone"
            testId="three-q-action"
            value={
              <>
                <div>Action: none pending (shell idle)</div>
                <div>Microphone: not listening</div>
              </>
            }
          />
          <FieldValue
            label="3 · Stop / deny path"
            testId="three-q-stop"
            value={
              <>
                <div>Esc single: stop speech + clear ink</div>
                <div>Esc double ≤1s: kill all</div>
                <div>Confirm: Cancel / Esc / Return = deny</div>
              </>
            }
          />
        </div>

        <div className="gd-kv-grid">
          <FieldValue label="App version" value={`${backend.status.appName} ${backend.version.version}`} />
          <FieldValue label="Backend source" value={backendLabel} testId="backend-source" />
          <FieldValue
            label="Build profile"
            value={`${backend.version.buildProfile} · ${backend.status.platform}/${backend.status.arch}`}
          />
          <FieldValue label="Backend wiring" value={backend.status.backendWiring} />
        </div>

        <Row
          label="Helper health"
          hint={backend.helper.detail}
        >
          <StatusPill tone={helperPillTone(backend.helper.state)}>{backend.helper.state}</StatusPill>
          {backend.helper.code !== "ok" && backend.helper.code !== "mock" ? (
            <StatusPill tone="neutral">{backend.helper.code}</StatusPill>
          ) : null}
          {backend.helper.simulated ? (
            <StatusPill tone="neutral">stub / mock</StatusPill>
          ) : backend.helper.liveProbe ? (
            <StatusPill tone="info">live probe</StatusPill>
          ) : null}
        </Row>
        <Row label="Relay state" hint={backend.relay.detail}>
          <StatusPill tone={relayPillTone(backend.relay.state)}>{backend.relay.state}</StatusPill>
          {backend.relay.code !== "ok" && backend.relay.code !== "mock" ? (
            <StatusPill tone="neutral">{backend.relay.code}</StatusPill>
          ) : null}
          {backend.relay.simulated ? (
            <StatusPill tone="neutral">stub / mock</StatusPill>
          ) : backend.relay.liveProbe ? (
            <StatusPill tone="info">live probe</StatusPill>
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
        <Row label="Backend session" hint={backend.status.session.detail}>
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
          {backend.status.session.simulated ? <StatusPill tone="neutral">stub / mock</StatusPill> : null}
          <StatusPill tone="info">session_status wired</StatusPill>
        </Row>
        <Row
          label="Consent gate (UI)"
          hint="Consent is a UI gate; the session service still requires a reachable helper and runs dry-run by default. Rust SafetyGate stays authoritative for confirmations and drive consent."
        >
          <StatusPill tone={gate.sessionAllowed ? "ok" : "bad"}>
            {gate.sessionAllowed ? "session allowed by consent" : "session blocked"}
          </StatusPill>
          <StatusPill tone={gate.frameCaptureAllowed ? "ok" : "bad"}>
            {gate.frameCaptureAllowed ? "frames allowed by consent" : "zero frames"}
          </StatusPill>
          <StatusPill tone="neutral">{consent.reason}</StatusPill>
        </Row>
        <div className="gd-notice">
          Consent: {consent.valid ? `recorded for ${consent.recipients.length || "0 external"} recipient(s)` : `missing or invalid (${consent.reason})`}.
          Recipients are computed as the union of planner/live/STT/decider/key providers; loopback and local models are never listed.
          Changing any recipient invalidates consent until re-approved.
        </div>
      </div>
    </Card>
  );
}
