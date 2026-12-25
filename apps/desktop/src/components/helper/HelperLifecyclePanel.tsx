import { Button } from "glisse";
import { Card, Notice, Row, StatusPill } from "../ui";
import { RefreshIcon } from "../icons";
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
  const mocked = status.simulated || source === "mock";
  const authRequired = status.state === "auth_required" || status.code === "auth_failed";
  const external = status.state === "external" || status.state === "auth_required";
  const preflight = status.preflight;
  return (
    <div className="gd-stack">
      <Row label="Status" hint={status.detail}>
        <StatusPill tone={helperLifecycleTone(status.state)}>
          {helperLifecycleLabel(status.state)}
        </StatusPill>
        {status.code !== "ok" && status.code !== "mock" ? (
          <StatusPill tone="neutral">{status.code}</StatusPill>
        ) : null}
        {mocked ? (
          <StatusPill tone="warn">web preview mock</StatusPill>
        ) : status.liveProbe ? (
          <StatusPill tone="info">live probe</StatusPill>
        ) : null}
        {status.ownedByApp ? <StatusPill tone="info">started by this app</StatusPill> : null}
        {status.state === "external" ? <StatusPill tone="warn">external process</StatusPill> : null}
        {status.tokenInMemory ? (
          <StatusPill tone="neutral">token in memory (never shown)</StatusPill>
        ) : (
          <StatusPill tone="neutral">no token in memory</StatusPill>
        )}
      </Row>
      <Row label="Socket path" hint="Argument > GOLDENDIVE_HELPER_SOCKET > state dir (StatePaths), parent forced to 0700.">
        <span className="gd-mono" data-testid="helper-socket-path">
          {status.socketPath || "(none)"}
        </span>
      </Row>
      <Row label="Process" hint="Spawned from the current app executable with argv [--helper, --socket, PATH] (no shell).">
        <span className="gd-mono" data-testid="helper-process-info">
          {status.pid ? `pid ${status.pid}` : "no process"}
          {status.helperVersion ? ` · v${status.helperVersion}` : ""}
        </span>
      </Row>
      <Row label="Helper binary preflight" hint={preflight.binaryPath || "binary path not resolved"}>
        <StatusPill tone={preflight.binaryExists && preflight.binaryExecutable ? "ok" : "bad"}>
          {preflight.binaryExists && preflight.binaryExecutable ? "executable" : "preflight failed"}
        </StatusPill>
      </Row>
      <Row
        label="TCC preflight (read-only)"
        hint={`Accessibility: ${formatTccFlag(preflight.accessibility)} · Screen Recording: ${formatTccFlag(
          preflight.screenRecording,
        )} · Input Monitoring: ${formatTccFlag(preflight.inputMonitoring)}`}
      >
        <StatusPill tone={preflight.tccProbed ? "info" : "neutral"}>
          {preflight.tccProbed ? "read-only preflight" : "not probed / unsupported"}
        </StatusPill>
      </Row>

      {mocked ? (
        <Notice tone="warn">
          Web preview mock: helper lifecycle controls are unavailable in the browser preview. No helper process is
          spawned, stopped or reported as running.
        </Notice>
      ) : null}
      {authRequired ? (
        <Notice tone="warn">
          Auth required: an external helper is present at this socket but this app holds no matching token in memory.
          Set <span className="gd-mono">GOLDENDIVE_HELPER_TOKEN</span> for an externally started helper or manage it
          manually; Start will not start a duplicate and Stop only stops helpers started by this app.
        </Notice>
      ) : null}
      {external && !authRequired ? (
        <Notice tone="info">
          External helper detected: it was not started by this app, so Stop helper is disabled and app exit will leave it
          running.
        </Notice>
      ) : null}
      {error && !authRequired ? (
        <Notice tone="bad">
          {errorCode ? <span className="gd-mono">{errorCode}: </span> : null}
          {error}
        </Notice>
      ) : null}
      {preflight.issues.length > 0 && !mocked ? (
        <Notice tone="bad">
          Preflight: {preflight.issues.join(" · ")}
        </Notice>
      ) : null}
      {status.outputTail && !mocked ? (
        <div className="gd-hint gd-mono" data-testid="helper-output-tail">
          helper output (bounded, redacted): {status.outputTail}
        </div>
      ) : null}
      {!mocked && status.lastError && status.state !== "running" && !error ? (
        <div className="gd-hint">last lifecycle note: {status.lastError}</div>
      ) : null}

      <Notice tone="info">
        <strong>TCC identity &amp; permissions:</strong> {HELPER_TCC_NOTE}
      </Notice>

      <div className="gd-row" style={{ justifyContent: "flex-end", gap: 8 }}>
        <Button size="sm" variant="glass" icon={<RefreshIcon />} onClick={onRefresh}>
          Refresh status
        </Button>
        <Button
          size="sm"
          variant="filled"
          disabled={mocked || busy !== "idle" || !helperCanStart(status)}
          loading={busy === "starting"}
          onClick={onStart}
        >
          Start helper
        </Button>
        <Button
          size="sm"
          variant="glass"
          disabled={mocked || busy !== "idle" || !helperCanStop(status)}
          loading={busy === "stopping"}
          onClick={onStop}
        >
          Stop helper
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
  const { lifecycle, start, stop } = useLifecycleController(onChanged);
  return (
    <Card
      title="Helper process"
      subtitle="Explicit local helper lifecycle · no auto-start on app launch · token kept in memory only"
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
