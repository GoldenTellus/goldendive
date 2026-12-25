//! Per-step validation, mode/safety gates, target resolution, secret resolution and dispatch.

use gd_protocol::Mode;
use gd_safety::Verdict;

use crate::coords::{capture_id_for, dims_for, resolve_step};
use crate::engine::action::{dispatch_step, StepResult};
use crate::engine::checks::{
    drive_step_confirmation, emit_step_finished, refused, request_confirmation, FrameCache,
    PreRefusal,
};
use crate::engine::waits::run_wait_step;
use crate::executor::Executor;
use crate::ir::{is_guide_allowed, is_mutating_op, ActionPlan, CoordSpace, Receipt, Step, Target};
use crate::policy::{EngineEvent, RunOptions};
use crate::secret::SecretValue;
use crate::validate::{
    check_egress, evaluate_safety, is_secret_step, secret_request, step_summary, validate_step,
};

fn finish_refused(
    plan: &ActionPlan,
    step: &Step,
    index: usize,
    opts: &RunOptions<'_>,
    events: &mut Vec<EngineEvent>,
    receipt: Receipt,
    stop: bool,
) -> StepResult {
    emit_step_finished(opts, events, plan, step, index, &receipt);
    StepResult::receipt(receipt, stop)
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_step(
    plan: &ActionPlan,
    step: &Step,
    index: usize,
    exec: &dyn Executor,
    opts: &RunOptions<'_>,
    events: &mut Vec<EngineEvent>,
    frames: &mut FrameCache<'_>,
    baseline: Option<&str>,
    precheck: Option<&PreRefusal>,
) -> StepResult {
    if let Some(pre) = precheck {
        let receipt = refused(plan, Some(step), pre.code.clone(), Some(pre.hint.clone()));
        return finish_refused(plan, step, index, opts, events, receipt, true);
    }
    if let Err(err) = validate_step(step) {
        let receipt = refused(plan, Some(step), err.code, Some(err.message));
        return finish_refused(plan, step, index, opts, events, receipt, true);
    }
    let needs_dims = matches!(
        &step.target,
        Some(Target::Point {
            space: CoordSpace::Norm1000,
            ..
        }) | Some(Target::Region {
            space: CoordSpace::Norm1000,
            ..
        })
    );
    if let Err(err) = frames.ensure_dims(needs_dims).await {
        let receipt = refused(plan, Some(step), "stale_context", Some(err.message));
        return finish_refused(plan, step, index, opts, events, receipt, true);
    }
    let dims = dims_for(plan.frame.as_ref(), frames.current.as_ref());
    let capture = capture_id_for(plan.frame.as_ref(), frames.current.as_ref());
    let resolved = match resolve_step(step, dims, capture.as_deref()) {
        Ok(resolved) => resolved,
        Err(err) => {
            let receipt = refused(plan, Some(step), err.code, Some(err.message));
            return finish_refused(plan, step, index, opts, events, receipt, true);
        }
    };
    if let Err(err) = check_egress(plan, &resolved, opts) {
        let receipt = refused(plan, Some(step), err.code, Some(err.message));
        return finish_refused(plan, step, index, opts, events, receipt, true);
    }
    if plan.mode == Mode::Guide {
        if !is_guide_allowed(&step.op) {
            let mut receipt = refused(
                plan,
                Some(step),
                "guide_refused",
                Some("op is not allowed in guide mode".into()),
            );
            receipt.evidence = Some(step_summary(step));
            return finish_refused(plan, step, index, opts, events, receipt, true);
        }
        let receipt = Receipt::unverifiable(&plan.plan_id, &step.step_id, "guide")
            .with_evidence(step_summary(step));
        return finish_refused(plan, step, index, opts, events, receipt, false);
    }
    if plan.readonly && is_mutating_op(&step.op) {
        let receipt = refused(
            plan,
            Some(step),
            "blocked_readonly",
            Some("mutating step refused in readonly mode".into()),
        );
        return finish_refused(plan, step, index, opts, events, receipt, true);
    }
    if opts.safety_enabled {
        let decision = evaluate_safety(plan, &resolved, opts);
        if decision.verdict == Verdict::Deny {
            let code = if decision.reason == "blocked_readonly" {
                "blocked_readonly"
            } else {
                "blocked_safety"
            };
            let receipt = refused(plan, Some(step), code, Some(decision.reason.clone()));
            return finish_refused(plan, step, index, opts, events, receipt, true);
        }
        if decision.verdict == Verdict::Confirm && plan.mode != Mode::DryRun {
            if let Err((code, hint)) = request_confirmation(plan, &resolved, opts, &decision.reason)
            {
                let receipt = refused(plan, Some(step), code, Some(hint));
                return finish_refused(plan, step, index, opts, events, receipt, true);
            }
        }
    }
    if plan.mode == Mode::DryRun {
        let receipt = Receipt::unverifiable(&plan.plan_id, &step.step_id, "dry-run")
            .with_evidence(step_summary(step));
        return finish_refused(plan, step, index, opts, events, receipt, false);
    }
    if plan.mode == Mode::Drive && is_mutating_op(&step.op) {
        if let Err((code, hint)) = drive_step_confirmation(plan, &resolved, opts) {
            let receipt = refused(plan, Some(step), code, Some(hint));
            return finish_refused(plan, step, index, opts, events, receipt, true);
        }
    }
    if step.op == "wait.condition" {
        return run_wait_step(plan, step, index, exec, opts, events, baseline).await;
    }
    let mut secret: Option<SecretValue> = None;
    if is_secret_step(step) {
        let Some((site, account)) = secret_request(step) else {
            let receipt = refused(
                plan,
                Some(step),
                "invalid_args",
                Some("secret.fill requires a site".into()),
            );
            return finish_refused(plan, step, index, opts, events, receipt, true);
        };
        let Some(source) = opts.secrets else {
            let receipt = refused(
                plan,
                Some(step),
                "secret_unavailable",
                Some("no secret source is configured".into()),
            );
            return finish_refused(plan, step, index, opts, events, receipt, true);
        };
        match source.resolve(&site, account.as_deref()) {
            Ok(value) => secret = Some(value),
            Err(err) => {
                let receipt = refused(plan, Some(step), err.code, Some(err.message));
                return finish_refused(plan, step, index, opts, events, receipt, true);
            }
        }
    }
    dispatch_step(
        plan,
        step,
        index,
        &resolved,
        secret.as_ref(),
        exec,
        opts,
        events,
    )
    .await
}
