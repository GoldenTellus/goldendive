import type { SessionStepEvent } from "../../lib/session";
import {
  SESSION_LIVE_STEP_LIMIT,
  sessionStepBadge,
  sessionStepTone,
} from "../../lib/sessionSteps";
import { StatusPill } from "../ui";
import { useI18n } from "../../hooks/useI18n";

export interface SessionLiveStepsProps {
  steps: SessionStepEvent[];
}

/** Compact live progress list for `session://step` events (bounded client-side). */
export function SessionLiveSteps({ steps }: SessionLiveStepsProps) {
  const { t } = useI18n();
  if (steps.length === 0) return null;
  const taskId = steps[steps.length - 1]?.taskId;
  return (
    <div
      className="gd-preview-card"
      style={{ marginTop: 12 }}
      data-testid="session-live-steps"
      role="region"
      aria-label={t("steps.ariaProgress")}
    >
      <div className="gd-task-row-top">
        <div className="gd-field-label">
          {t("steps.title")}
          {taskId ? ` · ${taskId}` : ""}
        </div>
        <StatusPill tone="info">
          {t("steps.streaming", { count: steps.length, limit: SESSION_LIVE_STEP_LIMIT })}
        </StatusPill>
      </div>
      <ul className="gd-list" style={{ marginTop: 6 }} aria-label={t("steps.ariaEvents")}>
        {steps.map((step, index) => (
          <li key={`${step.taskId}-${step.event}-${index}`} className="gd-list-item">
            <StatusPill tone={sessionStepTone(step)}>{sessionStepBadge(step)}</StatusPill>{" "}
            <strong className="gd-mono">{step.event}</strong>
            {step.stepId ? (
              <>
                {" "}
                · {t("steps.step")} <span className="gd-mono">{step.stepId}</span>
              </>
            ) : null}
            {step.op ? (
              <>
                {" "}
                · {t("steps.op")} <span className="gd-mono">{step.op}</span>
              </>
            ) : null}
            {typeof step.index === "number" ? <> · #{step.index}</> : null}
            {step.effect ? <> · {t("steps.effect", { value: step.effect })}</> : null}
            {step.route ? <> · {t("steps.route", { value: step.route })}</> : null}
            {step.errorCode ? <> · {t("steps.error", { value: step.errorCode })}</> : null}
            {step.outcome ? <> · {t("steps.wait", { value: step.outcome })}</> : null}
            {typeof step.attempt === "number" ? <> · {t("steps.attempt", { value: step.attempt })}</> : null}
            {typeof step.backoffMs === "number" ? <> · {t("steps.backoff", { value: step.backoffMs })}</> : null}
            {typeof step.timeoutMs === "number" ? <> · {t("steps.timeout", { value: step.timeoutMs })}</> : null}
            {step.mode ? <> · {t("steps.mode", { value: step.mode })}</> : null}
            {typeof step.stepCount === "number" ? <> · {t("steps.stepCount", { value: step.stepCount })}</> : null}
            {typeof step.stepsRun === "number" ? <> · {t("steps.stepsRun", { value: step.stepsRun })}</> : null}
            {step.timedOut ? <> · {t("steps.timedOut")}</> : null}
            {step.aborted ? <> · {t("steps.aborted")}</> : null}
            {step.reason ? <> · {step.reason}</> : null}
            {step.app ? <> · {t("steps.app")} {step.app}</> : null}
          </li>
        ))}
      </ul>
    </div>
  );
}
