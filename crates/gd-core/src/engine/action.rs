//! Per-step dispatch with retries, cancellation and effective timeout racing.

use std::time::Duration;

use crate::engine::checks::{
    cancelled_receipt, emit, emit_step_finished, retryable, step_timeout_for,
};
use crate::executor::{CoreError, CoreResult, Executor};
use crate::ir::{ActionEffect, ActionPlan, Receipt, Step};
use crate::policy::{EngineEvent, RunOptions};
use crate::secret::SecretValue;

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

enum DispatchOutcome {
    Completed(CoreResult<Receipt>),
    TimedOut(u64),
    Cancelled,
}

/// Failed timeout receipt: the action may have landed, so effect is `unverifiable` with `ok=false`.
fn step_timeout_receipt(plan: &ActionPlan, step: &Step, timeout_ms: u64) -> Receipt {
    let mut receipt = Receipt::confirmed(&plan.plan_id, &step.step_id)
        .with_effect(ActionEffect::Unverifiable)
        .with_error_code("step_timeout")
        .with_hint(format!("step did not complete within {timeout_ms} ms"));
    receipt.ok = false;
    receipt
}

async fn dispatch_once(
    plan: &ActionPlan,
    resolved: &Step,
    secret: Option<&SecretValue>,
    exec: &dyn Executor,
    timeout_ms: Option<u64>,
    opts: &RunOptions<'_>,
) -> DispatchOutcome {
    let call = async {
        match secret {
            Some(value) => exec.dispatch_secret(plan, resolved, value).await,
            None => exec.dispatch(plan, resolved).await,
        }
    };
    tokio::pin!(call);
    if let Some(ms) = timeout_ms {
        let sleep = tokio::time::sleep(Duration::from_millis(ms));
        tokio::pin!(sleep);
        if let Some(token) = opts.cancel {
            let cancelled = token.cancelled();
            tokio::pin!(cancelled);
            tokio::select! {
                biased;
                _ = &mut cancelled => DispatchOutcome::Cancelled,
                _ = &mut sleep => DispatchOutcome::TimedOut(ms),
                result = &mut call => DispatchOutcome::Completed(result),
            }
        } else {
            tokio::select! {
                biased;
                _ = &mut sleep => DispatchOutcome::TimedOut(ms),
                result = &mut call => DispatchOutcome::Completed(result),
            }
        }
    } else if let Some(token) = opts.cancel {
        let cancelled = token.cancelled();
        tokio::pin!(cancelled);
        tokio::select! {
            biased;
            _ = &mut cancelled => DispatchOutcome::Cancelled,
            result = &mut call => DispatchOutcome::Completed(result),
        }
    } else {
        DispatchOutcome::Completed(call.await)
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
    let timeout_ms = step_timeout_for(step);
    let mut attempt: u32 = 0;
    loop {
        match dispatch_once(plan, resolved, secret, exec, timeout_ms, opts).await {
            DispatchOutcome::TimedOut(ms) => {
                let receipt = step_timeout_receipt(plan, step, ms);
                emit_step_finished(opts, events, plan, step, index, &receipt);
                return StepResult::receipt(receipt, true);
            }
            DispatchOutcome::Cancelled => {
                let reason = opts
                    .cancel
                    .and_then(|t| t.reason())
                    .unwrap_or_else(|| "cancelled".into());
                let receipt = cancelled_receipt(plan, step, &reason);
                emit_step_finished(opts, events, plan, step, index, &receipt);
                return StepResult::aborted(receipt);
            }
            DispatchOutcome::Completed(Ok(r)) => {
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
            DispatchOutcome::Completed(Err(err))
                if attempt < opts.step_retries && retryable(&err) =>
            {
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
                    tokio::pin!(sleep);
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
                            _ = &mut sleep => {}
                        }
                    } else {
                        sleep.await;
                    }
                }
            }
            DispatchOutcome::Completed(Err(err)) => return StepResult::fatal(err),
        }
    }
}
