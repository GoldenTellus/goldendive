import { Button } from "glisse";
import { Card, Notice, Row, StatusPill } from "../ui";
import { RefreshIcon } from "../icons";
import { useI18n } from "../../hooks/useI18n";
import type { MessageKey } from "../../lib/i18n";

const HELPER_STATE_KEYS: Record<string, MessageKey> = {
  running: "helper.state.running",
  external: "helper.state.external",
  auth_required: "helper.state.auth_required",
  degraded: "helper.state.degraded",
  unavailable: "helper.state.unavailable",
  stopped: "helper.state.stopped",
  error: "helper.state.error",
  mock: "helper.state.mock",
};
import { useHelperLifecycle } from "../../hooks/useHelperLifecycle";
import {
  HELPER_TCC_NOTE,
  formatTccFlag,
  helperCanStart,
  helperCanStop,
  helperLifecycleLabel,
  helperLifecycleTone,
  type HelperLifecycleStatus,
} from "../../lib/helperLifecycle";

export interface HelperLifecycleViewProps {
  status: HelperLifecycleStatus;
  source: "tauri" | "mock";
  busy: "idle" | "starting" | "stopping";
  error: string | null;
  errorCode: string | null;
  onStart: () => void;
  onStop: () => void;
  onRefresh: () => void;
}

export function HelperLifecycleView({
  status,
  source,
  busy,
  error,
  errorCode,
  onStart,
  onStop,
  onRefresh,
}: HelperLifecycleViewProps) {
  const { t } = useI18n();
  const mocked = status.simulated || source === "mock";
  const authRequired = status.state === "auth_required" || status.code === "auth_failed";
  const external = status.state === "external" || status.state === "auth_required";
  const preflight = status.preflight;
  const stateLabel = HELPER_STATE_KEYS[status.state]
    ? t(HELPER_STATE_KEYS[status.state])
    : helperLifecycleLabel(status.state);
  return (
    <div className="gd-stack">
      <Row label={t("helper.status")} hint={status.detail}>
        <StatusPill tone={helperLifecycleTone(status.state)}>{stateLabel}</StatusPill>
        {status.code !== "ok" && status.code !== "mock" ? (
          <StatusPill tone="neutral">{status.code}</StatusPill>
        ) : null}
        {mocked ? (
          <StatusPill tone="warn">{t("helper.webPreviewMock")}</StatusPill>
        ) : status.liveProbe ? (
          <StatusPill tone="info">{t("common.liveProbe")}</StatusPill>
        ) : null}
        {status.ownedByApp ? <StatusPill tone="info">{t("helper.startedByApp")}</StatusPill> : null}
        {status.state === "external" ? <StatusPill tone="warn">{t("helper.externalProcess")}</StatusPill> : null}
        {status.tokenInMemory ? (
          <StatusPill tone="neutral">{t("helper.tokenInMemory")}</StatusPill>
        ) : (
          <StatusPill tone="neutral">{t("helper.noToken")}</StatusPill>
        )}
      </Row>
      <Row label={t("helper.socketPath")} hint="Argument > GOLDENDIVE_HELPER_SOCKET > state dir (StatePaths), parent forced to 0700.">
        <span className="gd-mono" data-testid="helper-socket-path">
          {status.socketPath || "(none)"}
        </span>
      </Row>
      <Row label={t("helper.process")} hint="Spawned from the current app executable with argv [--helper, --socket, PATH] (no shell).">
        <span className="gd-mono" data-testid="helper-process-info">
          {status.pid ? `pid ${status.pid}` : t("helper.noProcess")}
          {status.helperVersion ? ` · v${status.helperVersion}` : ""}
        </span>
      </Row>
      <Row label={t("helper.preflight")} hint={preflight.binaryPath || "binary path not resolved"}>
        <StatusPill tone={preflight.binaryExists && preflight.binaryExecutable ? "ok" : "bad"}>
          {preflight.binaryExists && preflight.binaryExecutable ? t("helper.executable") : t("helper.preflightFailed")}
        </StatusPill>
      </Row>
      <Row
        label={t("helper.tccPreflight")}
        hint={`Accessibility: ${formatTccFlag(preflight.accessibility)} · Screen Recording: ${formatTccFlag(
          preflight.screenRecording,
        )} · Input Monitoring: ${formatTccFlag(preflight.inputMonitoring)}`}
      >
        <StatusPill tone={preflight.tccProbed ? "info" : "neutral"}>
          {preflight.tccProbed ? "read-only preflight" : t("helper.notProbed")}
        </StatusPill>
      </Row>

      {mocked ? <Notice tone="warn">{t("helper.mockNotice")}</Notice> : null}
      {authRequired ? (
        <Notice tone="warn">
          {t("helper.authNoticeBefore")}
          <span className="gd-mono">GOLDENDIVE_HELPER_TOKEN</span>
          {t("helper.authNoticeAfter")}
        </Notice>
      ) : null}
      {external && !authRequired ? <Notice tone="info">{t("helper.externalNotice")}</Notice> : null}
      {error && !authRequired ? (
        <Notice tone="bad">
          {errorCode ? <span className="gd-mono">{errorCode}: </span> : null}
          {error}
        </Notice>
      ) : null}
      {preflight.issues.length > 0 && !mocked ? (
        <Notice tone="bad">{t("helper.preflightNotice", { issues: preflight.issues.join(" · ") })}</Notice>
      ) : null}
      {status.outputTail && !mocked ? (
        <div className="gd-hint gd-mono" data-testid="helper-output-tail">
          {t("helper.output", { tail: status.outputTail })}
        </div>
      ) : null}
      {!mocked && status.lastError && status.state !== "running" && !error ? (
        <div className="gd-hint">last lifecycle note: {status.lastError}</div>
      ) : null}

      <Notice tone="info">
        <strong>{t("helper.tccIdentity")}</strong> {preflight.tccNote || HELPER_TCC_NOTE}
      </Notice>

      <div className="gd-row" style={{ justifyContent: "flex-end", gap: 8 }}>
        <Button size="sm" variant="glass" icon={<RefreshIcon />} onClick={onRefresh}>
          {t("common.refreshStatus")}
        </Button>
        <Button
          size="sm"
          variant="filled"
          disabled={mocked || busy !== "idle" || !helperCanStart(status)}
          loading={busy === "starting"}
          onClick={onStart}
        >
          {t("helper.start")}
        </Button>
        <Button
          size="sm"
          variant="glass"
          disabled={mocked || busy !== "idle" || !helperCanStop(status)}
          loading={busy === "stopping"}
          onClick={onStop}
        >
          {t("helper.stop")}
        </Button>
      </div>
    </div>
  );
}

function useLifecycleController(onChanged?: () => void | Promise<void>) {
  const lifecycle = useHelperLifecycle();
  return {
    lifecycle,
    start: () => {
      void lifecycle.start().then(() => onChanged?.());
    },
    stop: () => {
      void lifecycle.stop().then(() => onChanged?.());
    },
  };
}

export function HelperLifecycleCard({ onChanged }: { onChanged?: () => void | Promise<void> }) {
  const { t } = useI18n();
  const { lifecycle, start, stop } = useLifecycleController(onChanged);
  return (
    <Card
      title={t("helper.title")}
      subtitle={t("helper.subtitle")}
      testId="helper-lifecycle-card"
    >
      <HelperLifecycleView
        status={lifecycle.status}
        source={lifecycle.source}
        busy={lifecycle.busy}
        error={lifecycle.error}
        errorCode={lifecycle.errorCode}
        onStart={start}
        onStop={stop}
        onRefresh={() => void lifecycle.refresh()}
      />
    </Card>
  );
}

export function HelperLifecyclePanel({ onChanged }: { onChanged?: () => void | Promise<void> }) {
  const { lifecycle, start, stop } = useLifecycleController(onChanged);
  return (
    <HelperLifecycleView
      status={lifecycle.status}
      source={lifecycle.source}
      busy={lifecycle.busy}
      error={lifecycle.error}
      errorCode={lifecycle.errorCode}
      onStart={start}
      onStop={stop}
      onRefresh={() => void lifecycle.refresh()}
    />
  );
}
