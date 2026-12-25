import { useEffect, useState } from "react";
import type { MouseEvent as ReactMouseEvent, KeyboardEvent as ReactKeyboardEvent } from "react";
import { Button, Progress, Slider, Switch } from "glisse";
import { Card, DemoBanner, Notice, Row, StatusPill } from "../ui";
import {
  API_CONFIRM_DEFAULT_SECONDS,
  TASK_APPROVAL_DEFAULT_SECONDS,
  TASK_APPROVAL_MAX_SECONDS,
  TASK_APPROVAL_MIN_SECONDS,
  UI_CONFIRM_MAX_SECONDS,
  UI_CONFIRM_MIN_SECONDS,
  VOICE_CONFIRM_AVAILABLE,
  approveConfirm,
  clampUiConfirmSeconds,
  countdownSeconds,
  createUiConfirm,
  denyConfirm,
  setConfirmHover,
  tickConfirm,
  voiceOverAnnouncement,
  type ApprovalSource,
  type ConfirmOutcome,
  type ConfirmState,
} from "../../lib/confirm";

const OUTCOME_LABELS: Record<ConfirmOutcome, string> = {
  pending: "Pending",
  approved: "Approved",
  denied: "Denied",
  timedOut: "Timed out → denied",
  withdrawn: "Withdrawn",
};

function outcomeTone(outcome: ConfirmOutcome) {
  if (outcome === "approved") return "ok" as const;
  if (outcome === "pending") return "info" as const;
  if (outcome === "withdrawn") return "neutral" as const;
  return "bad" as const;
}

export function ConfirmCard({ defaultSeconds, defaultManualOnly }: { defaultSeconds: number; defaultManualOnly: boolean }) {
  const [nonce, setNonce] = useState(0);
  const [seconds, setSeconds] = useState(clampUiConfirmSeconds(defaultSeconds));
  const [manualOnly, setManualOnly] = useState(defaultManualOnly);
  const [state, setState] = useState<ConfirmState>(() =>
    createUiConfirm(clampUiConfirmSeconds(defaultSeconds), { confirmId: "confirm-demo-0", manualOnly: defaultManualOnly }),
  );
  const [lastResult, setLastResult] = useState("Waiting for decision; timeout counts as deny.");

  useEffect(() => {
    if (state.outcome !== "pending") return;
    const timer = window.setInterval(() => {
      setState((prev) => tickConfirm(prev, 100));
    }, 100);
    return () => window.clearInterval(timer);
  }, [state.outcome, state.confirmId]);

  function reset(nextSeconds = seconds, nextManual = manualOnly) {
    const clamped = clampUiConfirmSeconds(nextSeconds);
    const nextNonce = nonce + 1;
    setNonce(nextNonce);
    setSeconds(clamped);
    setManualOnly(nextManual);
    setState(createUiConfirm(clamped, { confirmId: `confirm-demo-${nextNonce}`, manualOnly: nextManual }));
    setLastResult(`Reset to ${clamped}s${nextManual ? " (manualOnly: hover cannot pause)" : ""}.`);
  }

  function handleCancel() {
    setState(denyConfirm(state));
    setLastResult("Denied via Cancel button (the default action).");
  }

  function handleAllow(event: ReactMouseEvent<HTMLButtonElement>) {
    const source: ApprovalSource = event.detail === 0 ? "keyboard" : "click";
    const result = approveConfirm(state, source, state.elapsedMs);
    setState(result.state);
    if (result.accepted) {
      setLastResult(`Approved via ${source} after ${Math.round(state.elapsedMs)}ms.`);
    } else {
      setLastResult(`Approval ignored: ${result.rejectedReason ?? "rejected"}.`);
    }
  }

  function handleInjected() {
    const result = approveConfirm(state, "injected", state.elapsedMs);
    setState(result.state);
    setLastResult(`Approval ignored: ${result.rejectedReason ?? "rejected"} (injected events never approve).`);
  }

  function handleKeyDown(event: ReactKeyboardEvent<HTMLDivElement>) {
    if (event.key === "Escape") {
      event.preventDefault();
      setState(denyConfirm(state));
      setLastResult("Esc = deny in the confirm context.");
      return;
    }
    if (event.key === "Enter" || event.key === "Return") {
      const target = event.target as HTMLElement;
      if (target.tagName !== "BUTTON") {
        event.preventDefault();
        setState(denyConfirm(state));
        setLastResult("Return = default cancel; Allow once has no Return shortcut.");
      }
    }
  }

  const pending = state.outcome === "pending";

  return (
    <Card
      title="Confirmation"
      subtitle="Default cancel / Return semantics, 3s default countdown (1–10s), hover, timeout=deny"
      badge={<StatusPill tone={outcomeTone(state.outcome)}>{OUTCOME_LABELS[state.outcome]}</StatusPill>}
      testId="confirm-card"
    >
      <DemoBanner>
        UI semantics demo only; real task approvals appear in the Session / Run panel and are enforced by Rust SafetyGate.
        This card sends no confirm request.
      </DemoBanner>
      <div
        className="gd-preview-card"
        style={{ marginTop: 12 }}
        role="group"
        aria-label="Confirmation prompt demo"
        tabIndex={0}
        onKeyDown={handleKeyDown}
        onMouseEnter={() => setState((prev) => setConfirmHover(prev, true))}
        onMouseLeave={() => setState((prev) => setConfirmHover(prev, false))}
      >
        <div className="gd-task-row-top">
          <div>
            <div className="gd-task-title">Allow “Send invoice email”?</div>
            <div className="gd-task-meta">
              Demo action · {state.remainingMs > 0 ? `${countdownSeconds(state)}s remaining` : "expired"} ·{" "}
              {state.hoverPaused ? "hover paused" : "counting"}
            </div>
          </div>
          <StatusPill tone={pending ? "warn" : outcomeTone(state.outcome)}>{OUTCOME_LABELS[state.outcome]}</StatusPill>
        </div>
        <div style={{ margin: "10px 0" }}>
          <Progress value={state.totalMs - state.remainingMs} max={state.totalMs} aria-label="Confirmation countdown progress" />
        </div>
        <div className="gd-button-row">
          <Button variant="filled" onClick={handleCancel} data-testid="confirm-cancel">
            Cancel (default)
          </Button>
          <Button variant="glass" onClick={handleAllow} data-testid="confirm-allow">
            Allow once (no Return)
          </Button>
          <Button variant="glass" size="sm" onClick={handleInjected}>
            Simulate injected click
          </Button>
          <Button variant="glass" size="sm" onClick={() => reset()}>
            Reset
          </Button>
        </div>
        <div className="gd-sr-only" aria-live="assertive" aria-atomic="true" data-testid="confirm-announcement">
          {voiceOverAnnouncement(state)}
        </div>
      </div>

      <div style={{ marginTop: 12 }}>
        <Row
          label="UI countdown"
          hint={`Range ${UI_CONFIRM_MIN_SECONDS}–${UI_CONFIRM_MAX_SECONDS}s; changing the value resets the demo.`}
        >
          <span className="gd-mono">{seconds}s</span>
          <Slider
            aria-label="Confirmation seconds"
            value={seconds}
            min={UI_CONFIRM_MIN_SECONDS}
            max={UI_CONFIRM_MAX_SECONDS}
            step={1}
            onValueChange={(value) => reset(value, manualOnly)}
            style={{ width: 140 }}
          />
        </Row>
        <Row label="manualOnly" hint="When on, hover may not pause the local timer (still no Return shortcut).">
          <Switch
            aria-label="Confirmation manualOnly"
            checked={manualOnly}
            onCheckedChange={(checked) => reset(seconds, checked)}
          />
        </Row>
        <Row label="Simulate hover" hint="Hover pauses the local timer; leaving resumes. hoverPaused is not sent to Rust.">
          <Switch
            aria-label="Simulate confirmation hover"
            checked={state.hoverPaused}
            onCheckedChange={(checked) => setState((prev) => setConfirmHover(prev, checked))}
          />
        </Row>
        <div className="gd-kv-grid">
          <div className="gd-field-value">
            <div className="gd-field-label">Rejections counted</div>
            <div className="gd-field-content">{state.rejectionCounted ? "yes (timeout/deny)" : "no"}</div>
          </div>
          <div className="gd-field-value">
            <div className="gd-field-label">Approved by</div>
            <div className="gd-field-content">{state.approvedBy ?? "—"}</div>
          </div>
          <div className="gd-field-value">
            <div className="gd-field-label">Voice confirmation</div>
            <div className="gd-field-content">
              <StatusPill tone={VOICE_CONFIRM_AVAILABLE ? "ok" : "warn"}>
                {VOICE_CONFIRM_AVAILABLE ? "available" : "unavailable — use Cancel / Allow once"}
              </StatusPill>
            </div>
          </div>
        </div>
        <Notice tone="info">{lastResult}</Notice>
        <div className="gd-hint" style={{ marginTop: 8 }}>
          API default is {API_CONFIRM_DEFAULT_SECONDS}s; /agent/task approval_seconds is {TASK_APPROVAL_MIN_SECONDS}–
          {TASK_APPROVAL_MAX_SECONDS}s (default {TASK_APPROVAL_DEFAULT_SECONDS}s). requestWindow expiry cannot be paused;
          approval sources are click/keyboard only; too-early clicks are ignored; VoiceOver announces the full countdown.
        </div>
      </div>
    </Card>
  );
}
