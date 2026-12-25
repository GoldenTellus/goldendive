//! Wait, retry/dispatch and plan-level `until` execution for one step.

use std::time::Duration;

use serde_json::json;

use crate::engine::checks::{
    cancelled_receipt, emit, emit_step_finished, retryable, step_condition, wait_timeout_for,
    wait_with_cancel, DEFAULT_WAIT_TIMEOUT_MS,
};
use crate::executor::{CoreError, Executor, WaitOutcome};
use crate::ir::{ActionEffect, ActionPlan, Condition, Receipt, Step};
use crate::policy::{EngineEvent, RunOptions};
use crate::secret::SecretValue;
use crate::validate::condition_to_json;

/// Outcome of running one step: receipt (if produced), whether to stop, and error/abort state.
#[derive(Debug)]
pub(crate) struct StepResult {
    pub receipt: Option<Receipt>,
    pub stop: bool,
    pub refused: bool,
    pub aborted: bool,
    pub fatal: Option<CoreError>,
}

impl StepResult {
    pub(crate) fn receipt(receipt: Receipt, stop: bool) -> Self {
        let refused = receipt.effect == ActionEffect::Refused;
        Self {
            receipt: Some(receipt),
            stop: stop || refused,
            refused,
            aborted: false,
            fatal: None,
        }
    }
    pub(crate) fn aborted(receipt: Receipt) -> Self {
        Self {
            receipt: Some(receipt),
            stop: true,
            refused: false,
            aborted: true,
            fatal: None,
        }
    }
    pub(crate) fn fatal(err: CoreError) -> Self {
        Self {
            receipt: None,
            stop: true,
            refused: false,
            aborted: false,
            fatal: Some(err),
        }
    }
}

pub(crate) async fn run_wait_step(
    plan: &ActionPlan,
    step: &Step,
    index: usize,
    exec: &dyn Executor,
    opts: &RunOptions<'_>,
    events: &mut Vec<EngineEvent>,
    baseline: Option<&str>,
) -> StepResult {
    let Some(cond) = step_condition(step) else {
        let receipt = crate::engine::checks::refused(
            plan,
            Some(step),
            "invalid_args",
            Some("wait.condition requires a condition".into()),
        );
        emit_step_finished(opts, events, plan, step, index, &receipt);
        return StepResult::receipt(receipt, true);
    };
    let timeout = wait_timeout_for(step, plan);
    let wait_baseline = (cond == Condition::ScreenChanged)
        .then(|| baseline.map(str::to_string))
        .flatten();
    emit(
        opts,
        events,
        EngineEvent::WaitStarted {
            plan_id: plan.plan_id.clone(),
            step_id: Some(step.step_id.clone()),
            condition: cond.clone(),
            timeout_ms: timeout,
        },
    );
    let outcome = match wait_with_cancel(exec, &cond, timeout, wait_baseline.as_deref(), opts).await
    {
        None => {
            let reason = opts
                .cancel
                .and_then(|t| t.reason())
                .unwrap_or_else(|| "cancelled".into());
            let receipt = cancelled_receipt(plan, step, &reason);
            emit_step_finished(opts, events, plan, step, index, &receipt);
            return StepResult::aborted(receipt);
        }
        Some(Err(err)) => return StepResult::fatal(err),
        Some(Ok(outcome)) => outcome,
    };
    emit(
        opts,
        events,
        EngineEvent::WaitFinished {
            plan_id: plan.plan_id.clone(),
            step_id: Some(step.step_id.clone()),
            outcome,
        },
    );
    let (receipt, stop, aborted) = match outcome {
        WaitOutcome::Matched => (
            Receipt::confirmed(&plan.plan_id, &step.step_id)
                .with_route_op("wait")
                .with_evidence(json!({"condition": condition_to_json(&cond)})),
            false,
            false,
        ),
        WaitOutcome::TimedOut => (
            Receipt::suspected_noop(&plan.plan_id, &step.step_id)
                .with_route_op("wait")
                .with_error_code("wait_timeout")
                .with_hint(format!("condition not met in {timeout} ms")),
            true,
            false,
        ),
        WaitOutcome::Aborted => (
            Receipt::partial(&plan.plan_id, &step.step_id)
                .with_route_op("wait")
                .with_error_code("aborted")
                .with_hint("wait was aborted"),
            true,
            true,
        ),
    };
    emit_step_finished(opts, events, plan, step, index, &receipt);
    if aborted {
        StepResult::aborted(receipt)
    } else {
        StepResult::receipt(receipt, stop)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn dispatch_step(
    plan: &ActionPlan,
    step: &Step,
    index: usize,
    resolved: &Step,
    secret: Option<&SecretValue>,
    exec: &dyn Executor,
    opts: &RunOptions<'_>,
    events: &mut Vec<EngineEvent>,
) -> StepResult {
    let mut attempt: u32 = 0;
    loop {
        let result = match secret {
            Some(value) => exec.dispatch_secret(plan, resolved, value).await,
            None => exec.dispatch(plan, resolved).await,
        };
        match result {
            Ok(r) => {
                let mut receipt = r.normalized(&plan.plan_id, Some(&step.step_id));
                if let Some(secret) = secret {
                    receipt = receipt.redact_secret(secret);
                    if receipt.route.is_none() {
                        receipt.route = Some("secret".into());
                    }
                }
                emit_step_finished(opts, events, plan, step, index, &receipt);
                return StepResult::receipt(receipt, false);
            }
            Err(err) if attempt < opts.step_retries && retryable(&err) => {
                attempt += 1;
                let backoff = opts.retry_backoff_ms.saturating_mul(1u64 << attempt.min(8));
                emit(
                    opts,
                    events,
                    EngineEvent::StepRetry {
                        plan_id: plan.plan_id.clone(),
                        step_id: step.step_id.clone(),
                        attempt,
                        error_code: err.code.to_string(),
                        backoff_ms: backoff,
                    },
                );
                if backoff > 0 {
                    let sleep = tokio::time::sleep(Duration::from_millis(backoff));
                    if let Some(token) = opts.cancel {
                        let cancelled = token.cancelled();
                        tokio::pin!(cancelled);
                        tokio::select! {
                            biased;
                            _ = &mut cancelled => {
                                let reason = token.reason().unwrap_or_else(|| "cancelled".into());
                                let receipt = cancelled_receipt(plan, step, &reason);
                                emit_step_finished(opts, events, plan, step, index, &receipt);
                                return StepResult::aborted(receipt);
                            }
                            _ = sleep => {}
                        }
                    } else {
                        sleep.await;
                    }
                }
            }
            Err(err) => return StepResult::fatal(err),
        }
    }
}

/// Evaluate plan-level `until`; returns `(timed_out, aborted, fatal)`.
pub(crate) async fn run_until(
    plan: &ActionPlan,
    cond: &Condition,
    exec: &dyn Executor,
    opts: &RunOptions<'_>,
    events: &mut Vec<EngineEvent>,
    baseline: Option<&str>,
) -> (bool, bool, Option<CoreError>) {
    let timeout_ms = plan.timeout_ms.unwrap_or(DEFAULT_WAIT_TIMEOUT_MS);
    let wait_baseline = (cond == &Condition::ScreenChanged)
        .then(|| baseline.map(str::to_string))
        .flatten();
    emit(
        opts,
        events,
        EngineEvent::WaitStarted {
            plan_id: plan.plan_id.clone(),
            step_id: None,
            condition: cond.clone(),
            timeout_ms,
        },
    );
    match wait_with_cancel(exec, cond, timeout_ms, wait_baseline.as_deref(), opts).await {
        None => (false, true, None),
        Some(Err(err)) => (false, false, Some(err)),
        Some(Ok(outcome)) => {
            emit(
                opts,
                events,
                EngineEvent::WaitFinished {
                    plan_id: plan.plan_id.clone(),
                    step_id: None,
                    outcome,
                },
            );
            (
                outcome == WaitOutcome::TimedOut,
                outcome == WaitOutcome::Aborted,
                None,
            )
        }
    }
}
