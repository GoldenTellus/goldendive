//! Shared execution helpers: event emission, refusals, confirmations, waits and frame caching.
use gd_protocol::Mode;
use gd_safety::{ConfirmDecision, ConfirmRequest};

use crate::executor::{CoreError, CoreResult, Executor, Frame, WaitOutcome};
use crate::ir::{ActionPlan, Condition, Receipt, Step};
use crate::policy::{EngineEvent, RunOptions};
use crate::validate::condition_from_args;

pub(crate) const DEFAULT_WAIT_TIMEOUT_MS: u64 = 8000;

pub(crate) struct PreRefusal {
    pub(crate) code: String,
    pub(crate) hint: String,
}

pub(crate) fn emit(opts: &RunOptions<'_>, events: &mut Vec<EngineEvent>, event: EngineEvent) {
    if let Some(sink) = opts.events {
        sink.emit(&event);
    }
    events.push(event);
}

pub(crate) fn emit_step_finished(
    opts: &RunOptions<'_>,
    events: &mut Vec<EngineEvent>,
    plan: &ActionPlan,
    step: &Step,
    index: usize,
    receipt: &Receipt,
) {
    emit(
        opts,
        events,
        EngineEvent::StepFinished {
            plan_id: plan.plan_id.clone(),
            step_id: step.step_id.clone(),
            op: step.op.clone(),
            index,
            effect: receipt.effect,
            ok: receipt.ok,
            route: receipt.route.clone(),
            error_code: receipt.error_code.clone(),
        },
    );
}

pub(crate) fn refused(
    plan: &ActionPlan,
    step: Option<&Step>,
    code: impl Into<String>,
    hint: Option<String>,
) -> Receipt {
    let step_id = step.map(|s| s.step_id.clone()).unwrap_or_default();
    let mut r = Receipt::refused(&plan.plan_id, step_id, code);
    if step.is_none() {
        r.step_id = None;
    }
    if let Some(hint) = hint {
        r = r.with_hint(hint);
    }
    r
}

pub(crate) fn cancelled_receipt(plan: &ActionPlan, step: &Step, reason: &str) -> Receipt {
    Receipt::partial(&plan.plan_id, &step.step_id)
        .with_route_op("cancelled")
        .with_error_code("cancelled")
        .with_hint(reason)
}

pub(crate) fn retryable(err: &CoreError) -> bool {
    matches!(
        err.code,
        "timeout" | "busy" | "transient" | "network" | "unavailable" | "io"
    )
}

pub(crate) fn confirm_failure(decision: ConfirmDecision, reason: &str) -> Option<(String, String)> {
    match decision {
        ConfirmDecision::Approved => None,
        ConfirmDecision::Denied => Some((
            "confirmation_denied".into(),
            format!("confirmation denied: {reason}"),
        )),
        ConfirmDecision::TimedOut => Some((
            "confirmation_timeout".into(),
            format!("confirmation timed out: {reason}"),
        )),
        ConfirmDecision::Withdrawn => Some((
            "confirmation_withdrawn".into(),
            format!("confirmation withdrawn: {reason}"),
        )),
    }
}

pub(crate) fn request_confirmation(
    plan: &ActionPlan,
    step: &Step,
    opts: &RunOptions<'_>,
    reason: &str,
) -> Result<(), (String, String)> {
    if let Some(approval) = opts.approval {
        let request = ConfirmRequest {
            confirm_id: format!("{}-{}-confirm", plan.plan_id, step.step_id),
            cmd_id: None,
            summary: format!(
                "{} in {} ({reason})",
                step.op,
                plan.app.as_deref().unwrap_or("desktop")
            ),
            countdown_s: 60.0,
            manual_only: false,
        };
        let decision = approval.confirm(&request);
        return match confirm_failure(decision, reason) {
            None => Ok(()),
            Some(err) => Err(err),
        };
    }
    if plan.mode == Mode::Drive {
        if let Some(hook) = opts.drive_consent {
            let decision = hook.confirm_step(plan, step, reason);
            if let Some(err) = confirm_failure(decision, reason) {
                return Err(err);
            }
            return Ok(());
        }
    }
    Err((
        "confirmation_required".into(),
        format!("confirmation required but no approval hook is configured: {reason}"),
    ))
}

pub(crate) fn drive_step_confirmation(
    plan: &ActionPlan,
    step: &Step,
    opts: &RunOptions<'_>,
) -> Result<(), (String, String)> {
    let Some(hook) = opts.drive_consent else {
        return Err((
            "drive_consent_required".into(),
            "drive mode requires a consent/confirmation hook".into(),
        ));
    };
    let reason = "drive mode step";
    match confirm_failure(hook.confirm_step(plan, step, reason), reason) {
        None => Ok(()),
        Some(err) => Err(err),
    }
}

pub(crate) fn step_condition(step: &Step) -> Option<Condition> {
    if step.op == "wait.condition" {
        condition_from_args(&step.args)
    } else {
        None
    }
}

/// Per-step deadline: canonical `Step::timeout_ms` first, then legacy `args.timeout_ms`.
pub(crate) fn step_timeout_for(step: &Step) -> Option<u64> {
    step.timeout_ms.or_else(|| {
        step.args
            .get("timeout_ms")
            .filter(|value| !value.is_null())
            .and_then(|value| crate::validate::parse_timeout_ms_value(value).ok())
    })
}

pub(crate) fn wait_timeout_for(step: &Step, plan: &ActionPlan) -> u64 {
    step_timeout_for(step)
        .or_else(|| step.args.get("timeout").and_then(serde_json::Value::as_u64))
        .or(plan.timeout_ms)
        .unwrap_or(DEFAULT_WAIT_TIMEOUT_MS)
}

pub(crate) async fn wait_with_cancel(
    exec: &dyn Executor,
    cond: &Condition,
    timeout_ms: u64,
    baseline: Option<&str>,
    opts: &RunOptions<'_>,
) -> Option<CoreResult<WaitOutcome>> {
    if let Some(token) = opts.cancel {
        let cancelled = token.cancelled();
        tokio::pin!(cancelled);
        tokio::select! {
            biased;
            _ = &mut cancelled => None,
            result = exec.wait_until_with_baseline(cond, timeout_ms, baseline) => Some(result),
        }
    } else {
        Some(
            exec.wait_until_with_baseline(cond, timeout_ms, baseline)
                .await,
        )
    }
}

pub(crate) struct FrameCache<'a> {
    pub(crate) exec: &'a dyn Executor,
    pub(crate) app: Option<&'a str>,
    pub(crate) current: Option<Frame>,
}

impl<'a> FrameCache<'a> {
    pub(crate) async fn refresh(&mut self) -> CoreResult<&Frame> {
        if self.current.is_none() {
            self.current = Some(self.exec.frame(self.app).await?);
        }
        Ok(self.current.as_ref().expect("frame just loaded"))
    }
    pub(crate) async fn ensure_dims(&mut self, needed: bool) -> CoreResult<()> {
        if needed && self.current.is_none() {
            self.refresh().await?;
        }
        Ok(())
    }
}
