// Pure helpers for bounded live `session://step` event progress.

import type { SessionStepEvent } from "./session";

export const SESSION_LIVE_STEP_LIMIT = 64;

export type LiveStepsAction =
  | { type: "append"; event: SessionStepEvent }
  | { type: "reset" };

/** Append one step event, keeping only the newest 64; reset clears on new submit. */
export function liveStepsReducer(
  steps: SessionStepEvent[],
  action: LiveStepsAction,
): SessionStepEvent[] {
  if (action.type === "reset") return [];
  return [...steps, action.event].slice(-SESSION_LIVE_STEP_LIMIT);
}

export function sessionStepTone(
  step: SessionStepEvent,
): "ok" | "warn" | "bad" | "info" | "neutral" {
  if (step.errorCode) return "bad";
  if (step.event === "step_finished") return step.ok === false ? "bad" : "ok";
  if (step.event === "wait_finished") {
    if (step.outcome === "matched") return "ok";
    if (step.outcome === "timed_out") return "bad";
    return "warn";
  }
  if (step.event === "step_retry") return "warn";
  if (step.event === "plan_finished") return step.timedOut || step.aborted ? "warn" : "ok";
  if (step.event === "plan_cancelled" || step.event === "reset") return "warn";
  return "info";
}

export function sessionStepBadge(step: SessionStepEvent): string {
  if (step.event === "step_finished") return step.ok === false ? "failed" : "ok";
  if (step.event === "wait_finished") return step.outcome ?? "wait";
  if (step.event === "step_retry") return "retry";
  if (step.event === "plan_finished") {
    if (step.timedOut) return "timeout";
    if (step.aborted) return "aborted";
    return step.effect ?? "finished";
  }
  if (step.event === "plan_cancelled") return "cancelled";
  if (step.event === "plan_started") return "started";
  if (step.event === "step_started") return "running";
  if (step.event === "wait_started") return "waiting";
  if (step.event === "reset") return "reset";
  return step.event;
}
