//! Plan execution: precheck (frame/capture/drive consent), step loop, until, cancel and reset.

use std::time::Instant;

use gd_protocol::Mode;

use crate::coords::validate_frame_ref;
use crate::engine::action::run_until;
use crate::engine::checks::{
    cancelled_receipt, emit, emit_step_finished, refused, step_condition, FrameCache, PreRefusal,
};
use crate::engine::step::run_step;
use crate::engine::{summarize_effect, PlanOutcome};
use crate::executor::{CoreError, CoreResult, Executor};
use crate::ir::{ActionPlan, Condition, Receipt, Target};
use crate::policy::{EngineEvent, RunOptions};

async fn precheck_plan(
    plan: &ActionPlan,
    opts: &RunOptions<'_>,
    frames: &mut FrameCache<'_>,
) -> Option<PreRefusal> {
    let needs_capture_check = plan.steps.iter().any(|step| {
        matches!(
            &step.target,
            Some(Target::Element { snapshot_id, .. })
                if !matches!(
                    snapshot_id.trim(),
                    "" | "table" | "element-table" | "ax" | "ax-latest"
                )
        )
    });
    let mut precheck = None;
    if let Some(expected) = &plan.frame {
        if opts.refresh_frame {
            match frames.refresh().await {
                Ok(current) => {
                    if let Err(err) = validate_frame_ref(expected, current) {
                        precheck = Some(PreRefusal {
                            code: err.code.to_string(),
                            hint: err.message,
                        });
                    }
                }
                Err(err) => {
                    precheck = Some(PreRefusal {
                        code: "stale_context".into(),
                        hint: format!("frame refresh failed: {}", err.message),
                    });
                }
            }
        }
    } else if opts.refresh_frame && needs_capture_check {
        if let Err(err) = frames.refresh().await {
            precheck = Some(PreRefusal {
                code: "stale_context".into(),
                hint: format!("capture refresh failed: {}", err.message),
            });
        }
    }
    if plan.mode == Mode::Drive && precheck.is_none() {
        match opts.drive_consent {
            None => {
                precheck = Some(PreRefusal {
                    code: "drive_consent_required".into(),
                    hint: "drive mode requires a consent/confirmation hook".into(),
                })
            }
            Some(hook) if !hook.consent_plan(plan) => {
                precheck = Some(PreRefusal {
                    code: "drive_consent_denied".into(),
                    hint: "drive mode consent was not granted for this plan".into(),
                })
            }
            Some(_) => {}
        }
    }
    precheck
}

fn emit_started(
    plan: &ActionPlan,
    step: &crate::ir::Step,
    index: usize,
    opts: &RunOptions<'_>,
    events: &mut Vec<EngineEvent>,
) {
    emit(
        opts,
        events,
        EngineEvent::StepStarted {
            plan_id: plan.plan_id.clone(),
            step_id: step.step_id.clone(),
            op: step.op.clone(),
            index,
        },
    );
}

pub(crate) async fn run_plan(
    plan: &ActionPlan,
    exec: &dyn Executor,
    opts: &RunOptions<'_>,
) -> CoreResult<PlanOutcome> {
    let started = Instant::now();
    let app = plan.app.as_deref();
    let mut events = Vec::new();
    emit(
        opts,
        &mut events,
        EngineEvent::PlanStarted {
            plan_id: plan.plan_id.clone(),
            cursor: plan.cursor.clone(),
            mode: plan.mode,
            step_count: plan.steps.len(),
        },
    );
    let mut frames = FrameCache {
        exec,
        app,
        current: None,
    };
    let precheck = precheck_plan(plan, opts, &mut frames).await;
    let baseline_needed = plan.until == Some(Condition::ScreenChanged)
        || plan
            .steps
            .iter()
            .any(|s| step_condition(s) == Some(Condition::ScreenChanged));
    let baseline = if baseline_needed && matches!(plan.mode, Mode::Background | Mode::Drive) {
        exec.hash(app).await.ok()
    } else {
        None
    };
    let mut receipts: Vec<Receipt> = Vec::new();
    let mut refused_plan = false;
    let mut aborted = false;
    let mut timed_out = false;
    let mut fatal: Option<CoreError> = None;

    for (index, step) in plan.steps.iter().enumerate() {
        if index >= opts.max_steps {
            emit_started(plan, step, index, opts, &mut events);
            let receipt = refused(
                plan,
                Some(step),
                "step_budget_exceeded",
                Some(format!("step budget of {} exceeded", opts.max_steps)),
            );
            emit_step_finished(opts, &mut events, plan, step, index, &receipt);
            receipts.push(receipt);
            refused_plan = true;
            break;
        }
        if let Some(max) = opts.max_duration_ms {
            if started.elapsed().as_millis() as u64 >= max {
                emit_started(plan, step, index, opts, &mut events);
                let receipt = refused(
                    plan,
                    Some(step),
                    "budget_exceeded",
                    Some(format!("plan duration budget of {max} ms exceeded")),
                );
                emit_step_finished(opts, &mut events, plan, step, index, &receipt);
                receipts.push(receipt);
                refused_plan = true;
                break;
            }
        }
        if let Some(token) = opts.cancel {
            if token.is_cancelled() {
                let reason = token.reason().unwrap_or_else(|| "cancelled".into());
                let receipt = cancelled_receipt(plan, step, &reason);
                emit_started(plan, step, index, opts, &mut events);
                emit_step_finished(opts, &mut events, plan, step, index, &receipt);
                receipts.push(receipt);
                aborted = true;
                break;
            }
        }
        emit_started(plan, step, index, opts, &mut events);
        let result = run_step(
            plan,
            step,
            index,
            exec,
            opts,
            &mut events,
            &mut frames,
            baseline.as_deref(),
            precheck.as_ref(),
        )
        .await;
        if let Some(receipt) = result.receipt {
            receipts.push(receipt);
        }
        if result.refused {
            refused_plan = true;
        }
        if result.aborted {
            aborted = true;
        }
        if let Some(err) = result.fatal {
            fatal = Some(err);
        }
        if result.stop || result.aborted || fatal.is_some() {
            break;
        }
    }
    if let Some(pre) = &precheck {
        if plan.steps.is_empty() {
            let receipt = refused(plan, None, pre.code.clone(), Some(pre.hint.clone()));
            receipts.push(receipt);
            refused_plan = true;
        }
    }
    if fatal.is_none() && !refused_plan && !aborted {
        if let Some(cancel) = opts.cancel {
            if cancel.is_cancelled() {
                aborted = true;
            }
        }
    }
    if fatal.is_none() && !refused_plan && !aborted {
        if let Some(cond) = &plan.until {
            let (until_timed_out, until_aborted, until_fatal) =
                run_until(plan, cond, exec, opts, &mut events, baseline.as_deref()).await;
            timed_out = until_timed_out;
            aborted = until_aborted;
            fatal = until_fatal;
        }
    }
    if aborted {
        let reason = opts
            .cancel
            .and_then(|t| t.reason())
            .unwrap_or_else(|| "aborted".into());
        emit(
            opts,
            &mut events,
            EngineEvent::PlanCancelled {
                plan_id: plan.plan_id.clone(),
                reason,
            },
        );
    }
    if opts.reset_on_finish && matches!(plan.mode, Mode::Background | Mode::Drive) {
        exec.reset(app).await;
        emit(
            opts,
            &mut events,
            EngineEvent::Reset {
                plan_id: plan.plan_id.clone(),
                app: plan.app.clone(),
                reason: if fatal.is_some() {
                    "error".into()
                } else if aborted {
                    "aborted".into()
                } else if refused_plan {
                    "refused".into()
                } else {
                    "finished".into()
                },
            },
        );
    }
    let effect = if fatal.is_some() {
        crate::ir::ActionEffect::Refused
    } else {
        summarize_effect(&receipts)
    };
    let steps_run = receipts.iter().filter(|r| r.step_id.is_some()).count();
    emit(
        opts,
        &mut events,
        EngineEvent::PlanFinished {
            plan_id: plan.plan_id.clone(),
            effect,
            timed_out,
            aborted,
            steps_run,
        },
    );
    if let Some(err) = fatal {
        return Err(err);
    }
    Ok(PlanOutcome {
        receipts,
        effect,
        timed_out,
        aborted,
        steps_run,
        events,
    })
}
