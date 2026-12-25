//! Wait steps and plan-level `until` execution, including cancellation.

use serde_json::json;

use crate::engine::action::StepResult;
use crate::engine::checks::{
    cancelled_receipt, emit, emit_step_finished, refused, step_condition, wait_timeout_for,
    wait_with_cancel, DEFAULT_WAIT_TIMEOUT_MS,
};
use crate::executor::{CoreError, Executor, WaitOutcome};
use crate::ir::{ActionPlan, Condition, Receipt, Step};
use crate::policy::{EngineEvent, RunOptions};
use crate::validate::condition_to_json;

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
        let receipt = refused(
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
