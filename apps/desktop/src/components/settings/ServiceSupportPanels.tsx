import { Button } from "glisse";
import { Notice, Row, StatusPill } from "../ui";
import type { SettingsPanelProps } from "./types";
import { createBridge, helperPillTone, relayPillTone, REQUIRED_PERMISSION_ORDER } from "../../lib/bridge";
import { evaluateConsent, sessionGate } from "../../lib/onboarding";
import { useI18n } from "../../hooks/useI18n";
import { useState } from "react";

export function ServicePanel({ backend }: SettingsPanelProps) {
  const { t } = useI18n();
  return (
    <div className="gd-stack">
      <Row label={t("service.version")} hint={`${backend.version.tauriVersion} · ${backend.version.buildProfile}`}>
        <span className="gd-mono">
          {backend.version.name} {backend.version.version}
        </span>
      </Row>
      <Row label={t("service.helper")} hint={backend.helper.detail || t("common.none")}>
        <StatusPill tone={helperPillTone(backend.helper.state)}>{backend.helper.state}</StatusPill>
        <StatusPill tone="neutral">{backend.helper.code}</StatusPill>
        {backend.helper.liveProbe ? <StatusPill tone="info">{t("common.liveProbe")}</StatusPill> : null}
      </Row>
      {backend.helper.socketPath ? (
        <div className="gd-hint gd-mono">{backend.helper.socketPath}</div>
      ) : null}
      <Row label={t("service.relay")} hint={backend.relay.detail || t("common.none")}>
        <StatusPill tone={relayPillTone(backend.relay.state)}>{backend.relay.state}</StatusPill>
        <StatusPill tone="neutral">{backend.relay.code}</StatusPill>
      </Row>
      <Row label={t("service.session")} hint={backend.status.session.detail}>
        <StatusPill tone={backend.status.session.state === "ready" ? "ok" : "warn"}>
          {backend.status.session.state}
        </StatusPill>
      </Row>
      <Row label={t("service.permissions")} hint={backend.permissions.note}>
        <StatusPill tone={backend.permissions.probed ? "info" : "warn"}>
          {backend.permissions.probed ? t("common.probed") : t("common.notProbed")}
        </StatusPill>
        <span className="gd-mono">{backend.permissions.platform}</span>
      </Row>
      <Row label={t("service.commands")} hint={t("service.commandsHint")}>
        <StatusPill tone="neutral">{backend.status.commands.length}</StatusPill>
      </Row>
      <Notice tone="info">{t("service.notice")}</Notice>
      <div className="gd-button-row">
        <Button size="sm" variant="glass" onClick={() => void backend.refreshAll()}>
          {t("common.refreshStatus")}
        </Button>
      </div>
    </div>
  );
}

function diagnosticsSummary({ backend, onboarding }: SettingsPanelProps): string {
  const consent = evaluateConsent(onboarding);
  const gate = sessionGate(onboarding);
  const permissions = Object.fromEntries(
    REQUIRED_PERMISSION_ORDER.map((id) => [id, backend.permissions.items.find((item) => item.id === id)?.state ?? "unknown"]),
  );
  return JSON.stringify(
    {
      app: backend.version.name,
      version: backend.version.version,
      tauri: backend.version.tauriVersion,
      buildProfile: backend.version.buildProfile,
      source: backend.source,
      liveProbe: backend.status.liveProbe,
      platform: backend.permissions.platform,
      helper: { state: backend.helper.state, code: backend.helper.code, liveProbe: backend.helper.liveProbe },
      relay: { state: backend.relay.state, code: backend.relay.code, liveProbe: backend.relay.liveProbe },
      session: backend.status.session.state,
      permissions,
      consent: { valid: consent.valid, reason: consent.reason, recipients: consent.recipients.length },
      gate: { sessionAllowed: gate.sessionAllowed, frameCaptureAllowed: gate.frameCaptureAllowed },
      commands: backend.status.commands.length,
      note: "local diagnostics summary; no keys, tokens, transcripts or prompts included",
    },
    null,
    2,
  );
}

export function SupportPanel(props: SettingsPanelProps) {
  const { t } = useI18n();
  const { backend, onboarding } = props;
  const consent = evaluateConsent(onboarding);
  const gate = sessionGate(onboarding);
  const [copied, setCopied] = useState<"idle" | "ok" | "error">("idle");
  const [exporting, setExporting] = useState(false);
  const [exported, setExported] = useState<{ path: string; bytes: number } | null>(null);
  const [exportError, setExportError] = useState<string | null>(null);
  const summary = diagnosticsSummary(props);
  const permissions = backend.permissions.items;
  async function copy() {
    try {
      await navigator.clipboard.writeText(summary);
      setCopied("ok");
    } catch {
      setCopied("error");
    }
  }
  async function exportFile() {
    setExporting(true);
    setExportError(null);
    const result = await createBridge().exportDiagnostics(summary);
    setExporting(false);
    if (result.data) {
      setExported({ path: result.data.path, bytes: result.data.bytes });
    } else {
      setExported(null);
      setExportError(result.error ?? t("support.exportFailed"));
    }
  }
  return (
    <div className="gd-stack">
      <Notice tone="info">{t("support.localOnly")}</Notice>
      <Row label={t("support.version")} hint={`${backend.version.tauriVersion} · ${backend.version.buildProfile}`}>
        <span className="gd-mono">
          {backend.version.name} {backend.version.version}
        </span>
      </Row>
      <Row label={t("support.helperRelay")} hint={`${backend.helper.code} / ${backend.relay.code}`}>
        <StatusPill tone={helperPillTone(backend.helper.state)}>{backend.helper.state}</StatusPill>
        <StatusPill tone={relayPillTone(backend.relay.state)}>{backend.relay.state}</StatusPill>
      </Row>
      <Row
        label={t("support.permissions")}
        hint={permissions.map((item) => `${item.label}: ${item.state}`).join(" · ")}
      >
        <StatusPill tone={backend.permissions.probed ? "info" : "warn"}>
          {backend.permissions.probed ? t("common.probed") : t("common.notProbed")}
        </StatusPill>
      </Row>
      <Row
        label={t("support.consent")}
        hint={`${consent.reason} · recipients ${consent.recipients.length}`}
      >
        <StatusPill tone={consent.valid ? "ok" : "bad"}>
          {consent.valid ? t("support.consentValid") : t("support.consentInvalid")}
        </StatusPill>
        <StatusPill tone={gate.sessionAllowed ? "ok" : "bad"}>
          {gate.sessionAllowed ? t("support.sessionAllowed") : t("support.sessionBlocked")}
        </StatusPill>
      </Row>
      <Row label={t("support.source")} hint={t("support.sourceHint")}>
        <StatusPill tone={backend.source === "tauri" ? "info" : "warn"}>{backend.source}</StatusPill>
      </Row>
      <div className="gd-button-row">
        <Button size="sm" variant="glass" onClick={() => void copy()}>
          {t("support.copy")}
        </Button>
        {copied === "ok" ? <StatusPill tone="ok">{t("support.copied")}</StatusPill> : null}
        {copied === "error" ? <StatusPill tone="bad">{t("support.copyFailed")}</StatusPill> : null}
        <Button size="sm" variant="glass" loading={exporting} disabled={exporting} onClick={() => void exportFile()}>
          {exporting ? t("support.exporting") : t("support.export")}
        </Button>
        {exported ? (
          <StatusPill tone="ok">
            {t("support.exported", { bytes: exported.bytes })}
          </StatusPill>
        ) : null}
      </div>
      {exported ? <div className="gd-hint gd-mono">{t("support.exportedPath", { path: exported.path })}</div> : null}
      {exportError ? <Notice tone="bad">{t("support.exportFailedDetail", { error: exportError })}</Notice> : null}
      <pre className="gd-hint gd-mono" style={{ whiteSpace: "pre-wrap", maxHeight: 220, overflow: "auto" }}>
        {summary}
      </pre>
      <div className="gd-hint">{t("support.noExport")}</div>
    </div>
  );
}
