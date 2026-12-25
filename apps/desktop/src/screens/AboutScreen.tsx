import { Button } from "glisse";
import type { BackendSnapshot } from "../hooks/useBackend";
import type { OnboardingState } from "../lib/onboarding";
import { evaluateConsent, onboardingProgress, sessionGate } from "../lib/onboarding";
import type { ScreenId } from "../lib/screens";
import { REQUIRED_PERMISSION_ORDER, TAURI_COMMANDS } from "../lib/bridge";
import { Card, Notice, Row, StatusPill } from "../components/ui";
import { RefreshIcon } from "../components/icons";

export interface AboutScreenProps {
  backend: BackendSnapshot;
  onboarding: OnboardingState;
  onNavigate: (screen: ScreenId) => void;
}

const COMMAND_NOTES: Record<(typeof TAURI_COMMANDS)[number], string> = {
  backend_status: "stub / in-memory (version, platform, session/helper/relay summary; simulated=true)",
  app_version: "real package version + compile profile; Tauri version string",
  helper_health: "stub / in-memory (state=notConnected; helper supervisor not wired)",
  relay_state: "stub / in-memory (state=unconfigured; relay not wired)",
  permission_status: "real read-only macOS preflight (AXIsProcessTrusted, CGPreflight*, AVCaptureDevice status) + Karabiner path detection; unsupported/mock elsewhere",
  panel_specs: "real gd-desktop::spec_for mirror (specification only, liveProbe=false)",
};

export function AboutScreen({ backend, onboarding, onNavigate }: AboutScreenProps) {
  const consent = evaluateConsent(onboarding);
  const gate = sessionGate(onboarding);
  const progress = onboardingProgress(onboarding);
  const permissions = backend.permissions;
  const itemsById = new Map(permissions.items.map((item) => [item.id, item]));
  const realProbe = backend.source === "tauri" && permissions.probed;
  const sourceLabel =
    backend.source === "mock"
      ? "Web preview mock (Tauri backend unavailable)"
      : backend.status.simulated
        ? "Tauri backend · in-memory stub for status/helper/relay"
        : "Tauri backend";

  return (
    <div className="gd-grid">
      <Card
        title="About goldendive"
        subtitle="Version, runtime, provenance and the mock vs real backend boundary"
        badge={<StatusPill tone={backend.source === "mock" ? "warn" : "info"}>{backend.source === "mock" ? "mock preview" : "Tauri"}</StatusPill>}
        testId="about-screen"
      >
        <div className="gd-stack">
          <div className="gd-kv-grid">
            <div className="gd-field-value">
              <div className="gd-field-label">App version</div>
              <div className="gd-field-content">{backend.status.appName} {backend.version.version}</div>
            </div>
            <div className="gd-field-value">
              <div className="gd-field-label">Tauri version</div>
              <div className="gd-field-content">{backend.version.tauriVersion}</div>
            </div>
            <div className="gd-field-value">
              <div className="gd-field-label">Build profile</div>
              <div className="gd-field-content">{backend.version.buildProfile}</div>
            </div>
            <div className="gd-field-value">
              <div className="gd-field-label">Platform / arch</div>
              <div className="gd-field-content">{backend.status.platform} / {backend.status.arch}</div>
            </div>
          </div>

          <Row label="Backend source" hint={backend.status.backendWiring}>
            <StatusPill tone={backend.source === "mock" ? "warn" : "info"}>{sourceLabel}</StatusPill>
            {backend.loading ? <StatusPill tone="neutral">refreshing…</StatusPill> : null}
          </Row>
          <Row label="Helper health" hint={backend.helper.detail}>
            <StatusPill tone={backend.helper.state === "ok" ? "ok" : "warn"}>{backend.helper.state}</StatusPill>
            {backend.helper.simulated ? <StatusPill tone="neutral">stub / mock</StatusPill> : null}
          </Row>
          <Row label="Relay state" hint={backend.relay.detail}>
            <StatusPill tone={backend.relay.state === "configured" ? "ok" : "warn"}>{backend.relay.state}</StatusPill>
            {backend.relay.simulated ? <StatusPill tone="neutral">stub / mock</StatusPill> : null}
          </Row>
          <Row label="Session state" hint={backend.status.session.detail}>
            <StatusPill tone="warn">{backend.status.session.state}</StatusPill>
            {backend.status.session.simulated ? <StatusPill tone="neutral">stub / mock</StatusPill> : null}
          </Row>
          <Row
            label="Consent / onboarding gate"
            hint={`Onboarding progress ${progress.seenCount}/${progress.totalSteps}. UI gate only; Rust/SafetyGate is authoritative once wired.`}
          >
            <StatusPill tone={consent.valid ? "ok" : "bad"}>
              {consent.valid ? `consent valid (${consent.recipients.length} recipients)` : `consent ${consent.reason}`}
            </StatusPill>
            <StatusPill tone={gate.sessionAllowed ? "ok" : "bad"}>
              {gate.sessionAllowed ? "session allowed by consent" : "zero session / zero frames"}
            </StatusPill>
          </Row>

          <div className="gd-button-row">
            <Button
              size="sm"
              variant="filled"
              icon={<RefreshIcon />}
              loading={backend.loading}
              onClick={() => void backend.refreshAll()}
            >
              Refresh diagnostics
            </Button>
            <Button
              size="sm"
              variant="glass"
              icon={<RefreshIcon />}
              loading={backend.refreshingPermissions}
              onClick={() => void backend.refreshPermissions()}
            >
              Refresh permission probe
            </Button>
            <Button size="sm" variant="glass" onClick={() => onNavigate("onboarding")}>
              Open Permissions &amp; onboarding
            </Button>
          </div>
          {backend.error ? <Notice tone="warn">Last refresh warning: {backend.error}</Notice> : null}
        </div>
      </Card>

      <Card
        title="Diagnostics snapshot"
        subtitle="Backend commands, permission probe and privacy boundaries"
        badge={<StatusPill tone={realProbe ? "info" : "warn"}>{realProbe ? "real OS preflight" : "not probed (mock)"}</StatusPill>}
      >
        <div className="gd-stack">
          <div>
            <div className="gd-field-label" style={{ marginBottom: 5 }}>
              Permission probe ({permissions.platform})
            </div>
            <div className="gd-button-row">
              {REQUIRED_PERMISSION_ORDER.map((id) => {
                const item = itemsById.get(id);
                if (!item) return null;
                return (
                  <StatusPill
                    key={id}
                    tone={
                      item.state === "granted"
                        ? "ok"
                        : item.state === "denied" || item.state === "error"
                          ? "bad"
                          : item.state === "notGranted"
                            ? "warn"
                            : "neutral"
                    }
                  >
                    {item.label}: {item.state}
                  </StatusPill>
                );
              })}
              <StatusPill tone={permissions.driverExtension.state === "installed" ? "ok" : "neutral"}>
                driver extension: {permissions.driverExtension.state}
              </StatusPill>
            </div>
            <div className="gd-hint" style={{ marginTop: 6 }}>
              {permissions.note}
            </div>
          </div>

          <div>
            <div className="gd-field-label" style={{ marginBottom: 5 }}>
              Tauri command surface
            </div>
            <table className="gd-table">
              <thead>
                <tr>
                  <th>Command</th>
                  <th>Shell behavior</th>
                </tr>
              </thead>
              <tbody>
                {TAURI_COMMANDS.map((command) => (
                  <tr key={command}>
                    <td>
                      <span className="gd-mono">{command}</span>
                    </td>
                    <td>{COMMAND_NOTES[command]}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>

          <Notice tone="info">
            Offline diagnostic export is <strong>not implemented</strong> in this shell — there is no fake export button.
            Logs are local-only; no remote telemetry is sent. Support/diagnostics redaction (64KB tail, field whitelist)
            lands with gd-trace wiring.
          </Notice>
        </div>
      </Card>

      <Card title="Remaining gaps & next wiring steps" subtitle="What this shell intentionally does not claim yet" className="gd-grid-wide">
        <div className="gd-stack">
          <ul className="gd-list">
            <li className="gd-list-item">Native macOS panels/windows: NSPanel nonactivating, screenSaver level, click-through hit rects, multi-Space/multi-display, sharingType runtime probe, NSVisualEffectView — not created by this shell.</li>
            <li className="gd-list-item">Backend wiring: gd-mcp/helper socket, relay/provider calls, Keychain key storage, local model install/download, TaskStore/history persistence and ClockReport stream — stubbed or demo data.</li>
            <li className="gd-list-item">Voice: hotkeys/voice key, microphone capture, STT/TTS, waveforms, barge-in and pause semantics — settings only.</li>
            <li className="gd-list-item">UI completeness: 14 Settings panels (subset present), en/zh-Hans/zh-Hant i18n, light theme, shortcut recording, screenshot/behavior regression, VoiceOver/reduced-motion/increased-contrast audit.</li>
            <li className="gd-list-item">Native tester self-check panel and offline diagnostics export/bundle — not wired.</li>
            <li className="gd-list-item">Starter icons inherited from the Tauri PoC are placeholders and must be replaced with original goldendive assets before release (scope N-06).</li>
          </ul>
          <div className="gd-hint">
            Provenance: promoted from <span className="gd-mono">spikes/tauri-glisse-poc</span> on main; stack Tauri 2 + React 19 +
            TypeScript + Vite + Glisse 1.0.2 (glisse is MIT). No upstream Skypro/OpenSkydive/StarDive brand assets or source
            files are copied here.
          </div>
        </div>
      </Card>
    </div>
  );
}
