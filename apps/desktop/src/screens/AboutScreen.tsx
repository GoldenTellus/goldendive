import { Button } from "glisse";
import type { BackendSnapshot } from "../hooks/useBackend";
import type { OnboardingState } from "../lib/onboarding";
import { evaluateConsent, onboardingProgress, sessionGate } from "../lib/onboarding";
import type { ScreenId } from "../lib/screens";
import {
  REQUIRED_PERMISSION_ORDER,
  TAURI_COMMANDS,
  helperPillTone,
  relayPillTone,
} from "../lib/bridge";
import { Card, Notice, Row, StatusPill } from "../components/ui";
import { RefreshIcon } from "../components/icons";

export interface AboutScreenProps {
  backend: BackendSnapshot;
  onboarding: OnboardingState;
  onNavigate: (screen: ScreenId) => void;
}

const COMMAND_NOTES: Record<(typeof TAURI_COMMANDS)[number], string> = {
  backend_status: "real compile metadata + concurrent read-only helper/relay socket probes (structured unavailable on missing/refused/timeout/malformed); session state is ready/blocked based on helper availability; simulated=false",
  app_version: "real package version + compile profile; Tauri version string",
  helper_health: "read-only Unix-socket JSONL health probe (~/.local/state/goldendive/native.sock, GOLDENDIVE_HELPER_SOCKET, or socketPath arg; GOLDENDIVE_HELPER_TOKEN auth); never starts the helper",
  relay_state: "read-only control-socket status probe ($TMPDIR/goldendive-input-relay-<uid>.sock, GOLDENDIVE_INPUT_RELAY_SOCK, or socketPath arg); parses safety/counters/bridge/taps; unavailable if worker not running; never arms relay",
  permission_status: "real read-only macOS preflight (AXIsProcessTrusted, CGPreflight*, AVCaptureDevice status) + Karabiner path detection; unsupported/mock elsewhere",
  panel_specs: "real gd-desktop::spec_for mirror (specification only, liveProbe=false)",
  panel_state: "shell-tracked secondary panel window state (open/visible/click-through/spec + capabilities); no CGWindowList probe (liveProbe=false)",
  open_panel: "create or show a real secondary WebView panel window (hud|draw|point|taskboard|output); allowlisted input, safe defaults from gd-desktop::spec_for",
  close_panel: "destroy a secondary panel window and reset its click-through override to the spec default",
  hide_panels: "hide all open secondary panel windows (windows stay alive; open_panel shows them again)",
  set_panel_click_through: "set ignore_cursor_events on an open panel window (allowlisted id + bool; default from spec)",
  session_status: "real helper probe + session summary: socket, mode (dry-run default), active task, queue, pending approval; simulated=false",
  submit_task: "in-process gd-mcp ControlPlane /agent/task + LiveRuntimeBackend/helper socket; deterministic line-DSL planner (optional model planner when provider config + key exist); 400 invalid args, 409 conflict, 503 helper/planner unavailable; dry-run default, background explicit, drive needs consent + confirmation",
  approve_task: "allow/deny the active pending SafetyGate/consent approval; timeout counts as deny; no step runs before Allow",
  stop_task: "stop the active task or a specific task id; cancels pending approval or cooperative engine cancellation",
  task_status: "last 30 steps/receipts for a task (default: most recent); redacted, bounded",
  task_history: "bounded in-memory local history (32 entries, in-memory only, no raw instruction/typed text, redacted)",
  list_pending_approval: "pending approval payload for the active task, if any; enriched with remaining/expired window",
  helper_start: "explicit lifecycle start: preflight helper binary/TCC, spawn the current app executable with argv [--helper, --socket, PATH] (no shell), random token via child env only, readiness wait with timeout, single-instance/external detection, failure cleanup",
  helper_stop: "stop only a helper started by this app: authenticated JSONL shutdown → SIGTERM → SIGKILL fallback with bounded timeouts, socket/state cleanup; external helpers are never stopped",
  helper_status: "helper lifecycle status: owned/external/auth_required/degraded/error, socket path, pid, preflight/TCC note, tokenInMemory boolean only (raw token never returned)",
  provider_config_get: "read config.json from the StatePaths config dir, validate via gd-config, report provider env key presence as booleans only",
  provider_config_save: "validate provider input via gd-config (name/base_url/model/api_key_env only; unknown fields rejected, raw secrets rejected), atomic 0600 write + reload",
  voice_status: "current desktop voice status (state/active/muted/helperAvailable/helperCode/engineReady/mode/pendingTurns); read-only helper probe when idle, never auto-starts",
  voice_start: "start helper capture + cloud STT + VoiceRunner/bridge + helper AVSpeech TTS; 400 invalid_args (incl. wake), 503 provider_not_configured/stt_key_missing/helper_unavailable; idempotent while running",
  voice_poll: "poll bounded capture/transcript/TTS events while running; empty when idle; PCM and tool arguments are never serialized",
  voice_stop: "gracefully stop capture/TTS/playback (idempotent); does not stop a session task",
  voice_cancel: "cancel capture/utterance/TTS/playback immediately (idempotent); does not stop a session task",
  voice_ptt: "push-to-talk press/release; idle/stopped is a no-op with empty events",
  voice_speak: "speak bounded text via helper AVSpeech TTS; 409 voice_not_started when no session exists, 400 empty/too-long text",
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
      : backend.status.liveProbe
        ? "Tauri backend · live helper/relay probes"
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
            <Row
              label="Relay safety / bridge / taps"
              hint={backend.relay.bridge?.detail || "Parsed from the relay control-socket status reply."}
            >
              <StatusPill tone={backend.relay.safety.enabled ? "ok" : "warn"}>
                safety {backend.relay.safety.enabled ? "enabled" : "disabled"}
              </StatusPill>
              <StatusPill tone={backend.relay.safety.failClosed ? "ok" : "warn"}>
                failClosed={String(backend.relay.safety.failClosed)}
              </StatusPill>
              <StatusPill tone={backend.relay.safety.highRisk ? "warn" : "neutral"}>
                highRisk={String(backend.relay.safety.highRisk)}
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
                  taps complete={String(backend.relay.taps.complete)} prereqs={String(backend.relay.taps.prereqsReady)}
                </StatusPill>
              ) : null}
              {backend.relay.counters ? (
                <StatusPill tone="neutral">
                  counters events={backend.relay.counters.events} relayed={backend.relay.counters.relayed} safetyDenials=
                  {backend.relay.counters.safetyDenials}
                </StatusPill>
              ) : null}
            </Row>
          ) : null}
          <Row label="Session state" hint={backend.status.session.detail}>
            <StatusPill tone={backend.status.session.state === "ready" ? "ok" : backend.status.session.state === "blocked" ? "warn" : "neutral"}>
              {backend.status.session.state}
            </StatusPill>
            {backend.status.session.simulated ? <StatusPill tone="neutral">stub / mock</StatusPill> : null}
          </Row>
          <Row
            label="Consent / onboarding gate"
            hint={`Onboarding progress ${progress.seenCount}/${progress.totalSteps}. UI gate only; the session service requires a reachable helper and Rust/SafetyGate stays authoritative for confirmations/drive consent.`}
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
            <li className="gd-list-item">Native macOS panels/windows: secondary HUD/Draw/Point/Task board/Output WebView windows are created via Tauri commands, but NSPanel nonactivating style, screenSaver level, click-through hit rects, multi-Space/multi-display geometry, sharingType runtime probe (CGWindowList), NSVisualEffectView and CGEventTap remain unimplemented; Tauri maps on-top to floating level and sharingType via content_protected.</li>
            <li className="gd-list-item">Backend wiring: helper health and relay status are read-only socket probes; the in-process session service now wires session_status/submit_task/approve_task/stop_task/task_status/task_history/list_pending_approval through gd-mcp ControlPlane + LiveRuntimeBackend to the helper socket (dry-run default). Still unwired: helper start/stop (TCC-identity-safe spawn), relay arm/disarm from the UI, multi-turn gd-agent Session, Keychain key storage, local model install/download, persisted TaskStore/history (history is in-memory bounded) and ClockReport stream.</li>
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
