import type { SessionStepEvent } from "../../lib/session";
import {
  SESSION_LIVE_STEP_LIMIT,
  sessionStepBadge,
  sessionStepTone,
} from "../../lib/sessionSteps";
import { StatusPill } from "../ui";

export interface SessionLiveStepsProps {
  steps: SessionStepEvent[];
}

/** Compact live progress list for `session://step` events (bounded client-side). */
export function SessionLiveSteps({ steps }: SessionLiveStepsProps) {
  if (steps.length === 0) return null;
  const taskId = steps[steps.length - 1]?.taskId;
  return (
    <div
      className="gd-preview-card"
      style={{ marginTop: 12 }}
      data-testid="session-live-steps"
      role="region"
      aria-label="Live step progress"
    >
      <div className="gd-task-row-top">
        <div className="gd-field-label">Live step events{taskId ? ` · ${taskId}` : ""}</div>
        <StatusPill tone="info">
          {steps.length}/{SESSION_LIVE_STEP_LIMIT} · streaming
        </StatusPill>
      </div>
      <ul className="gd-list" style={{ marginTop: 6 }} aria-label="Live step events">
        {steps.map((step, index) => (
          <li key={`${step.taskId}-${step.event}-${index}`} className="gd-list-item">
            <StatusPill tone={sessionStepTone(step)}>{sessionStepBadge(step)}</StatusPill>{" "}
            <strong className="gd-mono">{step.event}</strong>
            {step.stepId ? (
              <>
                {" "}
                · step <span className="gd-mono">{step.stepId}</span>
              </>
            ) : null}
            {step.op ? (
              <>
                {" "}
                · op <span className="gd-mono">{step.op}</span>
              </>
            ) : null}
            {typeof step.index === "number" ? <> · #{step.index}</> : null}
            {step.effect ? <> · effect {step.effect}</> : null}
            {step.route ? <> · route {step.route}</> : null}
            {step.errorCode ? <> · error {step.errorCode}</> : null}
            {step.outcome ? <> · wait {step.outcome}</> : null}
            {typeof step.attempt === "number" ? <> · attempt {step.attempt}</> : null}
            {typeof step.backoffMs === "number" ? <> · backoff {step.backoffMs}ms</> : null}
            {typeof step.timeoutMs === "number" ? <> · timeout {step.timeoutMs}ms</> : null}
            {step.mode ? <> · mode {step.mode}</> : null}
            {typeof step.stepCount === "number" ? <> · {step.stepCount} step(s)</> : null}
            {typeof step.stepsRun === "number" ? <> · {step.stepsRun} run</> : null}
            {step.timedOut ? <> · timed out</> : null}
            {step.aborted ? <> · aborted</> : null}
            {step.reason ? <> · {step.reason}</> : null}
            {step.app ? <> · app {step.app}</> : null}
          </li>
        ))}
      </ul>
    </div>
  );
}
