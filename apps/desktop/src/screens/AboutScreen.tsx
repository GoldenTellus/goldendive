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
import { useI18n } from "../hooks/useI18n";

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
  panel_monitors: "sanitized Tauri monitor list (index/name/size/scale/position/primary) for the UI monitor selector; out-of-range indexes are rejected by open_panel",
  open_panel: "create or show a real secondary WebView panel window (hud|draw|point|taskboard|output); allowlisted input, optional validated monitor index from panel_monitors, safe defaults from gd-desktop::spec_for",
  close_panel: "destroy a secondary panel window and reset its click-through override to the spec default",
  hide_panels: "hide all open secondary panel windows (windows stay alive; open_panel shows them again)",
  set_panel_click_through: "set ignore_cursor_events on an open panel window (allowlisted id + bool; default from spec)",
  panel_native_probe: "in-process macOS NSWindow readback for an open panel: exact level (1000/999/3/0), collectionBehavior bits and sharingType; state not_open/unsupported when no window/non-macOS; no CGWindowList cross-check",
  session_status: "real helper probe + session summary: socket, mode (dry-run default), active task, queue, pending approval; simulated=false",
  submit_task: "in-process gd-mcp ControlPlane /agent/task + LiveRuntimeBackend/helper socket; deterministic line-DSL planner (optional model planner when provider config + key exist); 400 invalid args, 409 conflict, 503 helper/planner unavailable; dry-run default, background explicit, drive needs consent + confirmation",
  approve_task: "allow/deny the active pending SafetyGate/consent approval; timeout counts as deny; no step runs before Allow",
  stop_task: "stop the active task or a specific task id; cancels pending approval or cooperative engine cancellation",
  task_status: "last 30 steps/receipts for a task (default: most recent); redacted, bounded",
  task_history: "bounded in-memory local history (32 entries, in-memory only, no raw instruction/typed text, redacted)",
  list_pending_approval: "pending approval payload for the active task, if any; enriched with remaining/expired window",
  helper_start: "explicit lifecycle start: preflight binary/TCC, spawn the bundled goldendive-helper sidecar when present (or env/current-exe fallback) with argv [--helper, --socket, PATH] (no shell), random token via child env only, readiness wait with timeout, single-instance/external detection, failure cleanup",
  helper_stop: "stop only a helper started by this app: authenticated JSONL shutdown → SIGTERM → SIGKILL fallback with bounded timeouts, socket/state cleanup; external helpers are never stopped",
  helper_status: "helper lifecycle status: owned/external/auth_required/degraded/error, socket path, pid, preflight/TCC note, tokenInMemory boolean only (raw token never returned)",
  provider_config_get: "read config.json from the StatePaths config dir, validate via gd-config, report provider env key presence as booleans only",
  provider_config_save: "validate provider input via gd-config (name/base_url/model/api_key_env only; unknown fields rejected, raw secrets rejected), atomic 0600 write + reload",
  consent_status: "read backend-persisted first-use disclosure consent state (ok/missing/invalid/stale_version/unavailable) from the owner-only 0600 state file",
  consent_record: "record explicit acknowledgement for the current disclosure version and normalized recipient hosts via atomic 0600 state write; invalid/oversized/unsafe recipients fail closed",
  consent_revoke: "remove the backend consent record; future session submits and voice_start return 403 consent_required until re-acknowledged",
  memory_settings_get: "read fastbrain-memory.sqlite existence/stats/TTL+quota policy without creating a missing DB or clearing data",
  memory_settings_gc: "run explicit fastbrain GC (TTL + quota) on the local SQLite store and return refreshed stats plus evicted-row counts",
  memory_settings_clear: "clear all four fastbrain tables (tasks/files/history_items/history_blobs); requires explicit confirm=true, otherwise 400 confirmation_required",
  traces_settings_get: "read bounded redacted local trace metadata (traces*.jsonl sizes) and up to 100 newest events from the active trace tail; read-only, no clear/export",
  connected_agents_get: "static upstream-aligned 12-client preset catalog plus bounded loopback 127.0.0.1:18790/health probe; read-only, never edits client configs or sends credentials; client usage tracking not wired",
  diagnostics_export: "write the bounded redacted local support diagnostics summary under state_dir/diagnostics (0600, unique file, symlink-safe dir, ≤64KiB valid JSON, local only/never uploaded)",
  skills_settings_get: "read-only local/synced Markdown playbooks and plugin manifests with invalid entries surfaced explicitly; no sync/import/edit or plugin execution",
  skills_settings_read: "read one capped (8000 char) playbook body by validated local:/synced: id; symlink/oversize/invalid files fail closed",
  browser_settings_get: "read gd-mcp browser control policy status (state_dir/browsers.json): per-browser switches, first-use ack, mcpBrowserControl grant, fail-closed corrupt config view",
  browser_settings_set: "App-only write to enable/disable one supported browser; atomic policy update via shared gd-mcp BrowserPolicy",
  browser_settings_ack: "App-only write acknowledging the browser first-use prompt",
  browser_settings_mcp_grant: "App-only write granting/revoking mcpBrowserControl for MCP/plugin callers; revocation fails closed for those callers",
  voice_status: "current desktop voice status (state/active/muted/helperAvailable/helperCode/engineReady/mode/pendingTurns); read-only helper probe when idle, never auto-starts",
  voice_start: "start helper capture + cloud STT + VoiceRunner/bridge + helper AVSpeech TTS; 400 invalid_args (incl. wake), 503 provider_not_configured/stt_key_missing/helper_unavailable; idempotent while running",
  voice_poll: "poll bounded capture/transcript/TTS events while running; empty when idle; PCM and tool arguments are never serialized",
  voice_stop: "gracefully stop capture/TTS/playback (idempotent); does not stop a session task",
  voice_cancel: "cancel capture/utterance/TTS/playback immediately (idempotent); does not stop a session task",
  voice_ptt: "push-to-talk press/release; idle/stopped is a no-op with empty events",
  voice_speak: "speak bounded text via helper AVSpeech TTS; 409 voice_not_started when no session exists, 400 empty/too-long text",
  voice_take_turns: "drain bounded, redacted finalized voice turns for display (retains a bounded archive for dispatch-by-id); never logs transcript text",
  voice_dispatch_turns: "submit finalized voice turns through SessionService::submit_task (dry-run default, background explicit, drive rejected 400 drive_not_supported; 409 no_pending_turns, 409 run_in_progress, 503 planner_unavailable surfaced per turn)",
};

export function AboutScreen({ backend, onboarding, onNavigate }: AboutScreenProps) {
  const { t } = useI18n();
  const consent = evaluateConsent(onboarding);
  const gate = sessionGate(onboarding);
  const progress = onboardingProgress(onboarding);
  const permissions = backend.permissions;
  const itemsById = new Map(permissions.items.map((item) => [item.id, item]));
  const realProbe = backend.source === "tauri" && permissions.probed;
  const sourceLabel =
    backend.source === "mock"
      ? t("common.webPreviewUnavailable")
      : backend.status.liveProbe
        ? t("common.tauriBackendLive")
        : t("common.tauriBackend");

  return (
    <div className="gd-grid">
      <Card
        title={t("about.title")}
        subtitle={t("about.subtitle")}
        badge={<StatusPill tone={backend.source === "mock" ? "warn" : "info"}>{backend.source === "mock" ? t("common.mockPreview") : "Tauri"}</StatusPill>}
        testId="about-screen"
      >
        <div className="gd-stack">
          <div className="gd-kv-grid">
            <div className="gd-field-value">
              <div className="gd-field-label">{t("about.appVersion")}</div>
              <div className="gd-field-content">{backend.status.appName} {backend.version.version}</div>
            </div>
            <div className="gd-field-value">
              <div className="gd-field-label">{t("about.tauriVersion")}</div>
              <div className="gd-field-content">{backend.version.tauriVersion}</div>
            </div>
            <div className="gd-field-value">
              <div className="gd-field-label">{t("about.buildProfile")}</div>
              <div className="gd-field-content">{backend.version.buildProfile}</div>
            </div>
            <div className="gd-field-value">
              <div className="gd-field-label">{t("about.platformArch")}</div>
              <div className="gd-field-content">{backend.status.platform} / {backend.status.arch}</div>
            </div>
          </div>

          <Row label={t("about.backendSource")} hint={backend.status.backendWiring}>
            <StatusPill tone={backend.source === "mock" ? "warn" : "info"}>{sourceLabel}</StatusPill>
            {backend.loading ? <StatusPill tone="neutral">{t("about.refreshing")}</StatusPill> : null}
          </Row>
          <Row label={t("about.helperHealth")} hint={backend.helper.detail}>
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
          <Row label={t("about.relayState")} hint={backend.relay.detail}>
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
            <Row
              label={t("about.relaySafety")}
              hint={backend.relay.bridge?.detail || t("about.relayHint")}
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
          <Row label={t("about.sessionState")} hint={backend.status.session.detail}>
            <StatusPill tone={backend.status.session.state === "ready" ? "ok" : backend.status.session.state === "blocked" ? "warn" : "neutral"}>
              {backend.status.session.state}
            </StatusPill>
            {backend.status.session.simulated ? <StatusPill tone="neutral">{t("common.stubMock")}</StatusPill> : null}
          </Row>
          <Row
            label={t("about.consentGate")}
            hint={t("about.consentGateHint", { seen: progress.seenCount, total: progress.totalSteps })}
          >
            <StatusPill tone={consent.valid ? "ok" : "bad"}>
              {consent.valid
                ? t("about.consentValid", { count: consent.recipients.length })
                : t("about.consentState", { reason: consent.reason })}
            </StatusPill>
            <StatusPill tone={gate.sessionAllowed ? "ok" : "bad"}>
              {gate.sessionAllowed ? t("about.sessionAllowed") : t("about.zeroFrames")}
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
              {t("about.refreshDiagnostics")}
            </Button>
            <Button
              size="sm"
              variant="glass"
              icon={<RefreshIcon />}
              loading={backend.refreshingPermissions}
              onClick={() => void backend.refreshPermissions()}
            >
              {t("about.refreshPermission")}
            </Button>
            <Button size="sm" variant="glass" onClick={() => onNavigate("onboarding")}>
              {t("about.openOnboarding")}
            </Button>
          </div>
          {backend.error ? <Notice tone="warn">{t("about.lastWarning", { error: backend.error })}</Notice> : null}
        </div>
      </Card>

      <Card
        title={t("about.diagTitle")}
        subtitle={t("about.diagSubtitle")}
        badge={<StatusPill tone={realProbe ? "info" : "warn"}>{realProbe ? t("about.realPreflight") : t("about.notProbedMock")}</StatusPill>}
      >
        <div className="gd-stack">
          <div>
            <div className="gd-field-label" style={{ marginBottom: 5 }}>
              {t("about.permissionProbe", { platform: permissions.platform })}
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
                {t("about.driverExtension", { state: permissions.driverExtension.state })}
              </StatusPill>
            </div>
            <div className="gd-hint" style={{ marginTop: 6 }}>
              {permissions.note}
            </div>
          </div>

          <div>
            <div className="gd-field-label" style={{ marginBottom: 5 }}>
              {t("about.commandSurface")}
            </div>
            <table className="gd-table">
              <thead>
                <tr>
                  <th>{t("about.colCommand")}</th>
                  <th>{t("about.colBehavior")}</th>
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

          <Notice tone="info">{t("about.notImplemented")}</Notice>
        </div>
      </Card>

      <Card title={t("about.gapsTitle")} subtitle={t("about.gapsSubtitle")} className="gd-grid-wide">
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
            {t("about.provenance")}
          </div>
        </div>
      </Card>
    </div>
  );
}
