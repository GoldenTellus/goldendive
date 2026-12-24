use gd_protocol::Mode;

use crate::executor::{CoreResult, Executor, WaitOutcome};
use crate::ir::{is_guide_allowed, is_mutating_op, ActionEffect, ActionPlan, Receipt};

#[derive(Debug, Clone, PartialEq)]
pub struct PlanOutcome {
    pub receipts: Vec<Receipt>,
    pub effect: ActionEffect,
    pub timed_out: bool,
}

/// Aggregate per-step effects; refusals/noops win over partial/unverifiable/confirmed.
pub fn summarize_effect(receipts: &[Receipt]) -> ActionEffect {
    if receipts.is_empty() {
        return ActionEffect::Unverifiable;
    }
    if receipts.iter().any(|r| r.effect == ActionEffect::Refused) {
        return ActionEffect::Refused;
    }
    if receipts
        .iter()
        .any(|r| r.effect == ActionEffect::SuspectedNoop)
    {
        return ActionEffect::SuspectedNoop;
    }
    if receipts.iter().any(|r| r.effect == ActionEffect::Partial) {
        return ActionEffect::Partial;
    }
    if receipts
        .iter()
        .any(|r| r.effect == ActionEffect::Unverifiable)
    {
        return ActionEffect::Unverifiable;
    }
    ActionEffect::Confirmed
}

pub struct Engine;

impl Engine {
    /// Execute a plan honoring the four modes and readonly gating, then evaluate `until`.
    pub async fn run(plan: &ActionPlan, exec: &dyn Executor) -> CoreResult<PlanOutcome> {
        let mut receipts = Vec::with_capacity(plan.steps.len());
        for step in &plan.steps {
            let receipt = match plan.mode {
                Mode::Guide => {
                    if is_guide_allowed(&step.op) {
                        Receipt::unverifiable(&plan.plan_id, &step.step_id, "guide")
                    } else {
                        Receipt::refused(&plan.plan_id, &step.step_id, "guide_refused")
                    }
                }
                Mode::DryRun => Receipt::unverifiable(&plan.plan_id, &step.step_id, "dry-run"),
                Mode::Background | Mode::Drive => {
                    if plan.readonly && is_mutating_op(&step.op) {
                        Receipt::refused(&plan.plan_id, &step.step_id, "blocked_readonly")
                    } else {
                        exec.dispatch(plan, step).await?
                    }
                }
            };
            let refused = receipt.effect == ActionEffect::Refused;
            receipts.push(receipt);
            if refused {
                break;
            }
        }
        let timed_out = if let Some(cond) = &plan.until {
            let timeout_ms = plan.timeout_ms.unwrap_or(8000);
            exec.wait_until(cond, timeout_ms).await? == WaitOutcome::TimedOut
        } else {
            false
        };
        let effect = summarize_effect(&receipts);
        Ok(PlanOutcome {
            receipts,
            effect,
            timed_out,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::FakeExecutor;
    use crate::ir::{ActionPlan, Condition, CoordSpace, Step, Target};

    fn plan(mode: Mode, steps: Vec<Step>) -> ActionPlan {
        ActionPlan::new("p1", mode, steps)
    }

    #[tokio::test]
    async fn dry_run_never_dispatches() {
        let exec = FakeExecutor::new();
        let p = plan(
            Mode::DryRun,
            vec![Step::new("s1", "pointer.click"), Step::new("s2", "type")],
        );
        let out = Engine::run(&p, &exec).await.unwrap();
        assert_eq!(out.receipts.len(), 2);
        assert!(out
            .receipts
            .iter()
            .all(|r| r.effect == ActionEffect::Unverifiable));
        assert!(exec.dispatched_ops().is_empty());
    }

    #[tokio::test]
    async fn guide_allows_whitelist_and_refuses_input() {
        let exec = FakeExecutor::new();
        let p = plan(
            Mode::Guide,
            vec![
                Step::new("s1", "say"),
                Step::new("s2", "pointer.click"),
                Step::new("s3", "overlay.draw"),
            ],
        );
        let out = Engine::run(&p, &exec).await.unwrap();
        assert_eq!(out.receipts.len(), 2);
        assert_eq!(out.receipts[0].effect, ActionEffect::Unverifiable);
        assert_eq!(out.receipts[1].effect, ActionEffect::Refused);
        assert_eq!(out.receipts[1].error_code.as_deref(), Some("guide_refused"));
        assert_eq!(out.effect, ActionEffect::Refused);
        assert!(exec.dispatched_ops().is_empty());
    }

    #[tokio::test]
    async fn background_dispatches_and_aggregates() {
        let exec = FakeExecutor::new();
        let mut step = Step::new("s1", "pointer.click");
        step.target = Some(Target::Point {
            x: 10.0,
            y: 20.0,
            space: CoordSpace::Px,
        });
        let p = plan(Mode::Background, vec![step, Step::new("s2", "type")]);
        let out = Engine::run(&p, &exec).await.unwrap();
        assert_eq!(out.receipts.len(), 2);
        assert_eq!(out.effect, ActionEffect::Confirmed);
        assert_eq!(
            exec.dispatched_ops(),
            vec!["pointer.click".to_string(), "type".to_string()]
        );
    }

    #[tokio::test]
    async fn readonly_refuses_mutating_before_dispatch() {
        let exec = FakeExecutor::new();
        let mut p = plan(
            Mode::Background,
            vec![
                Step::new("s1", "pointer.click"),
                Step::new("s2", "observe.region"),
            ],
        );
        p.readonly = true;
        let out = Engine::run(&p, &exec).await.unwrap();
        assert_eq!(out.receipts.len(), 1);
        assert_eq!(
            out.receipts[0].error_code.as_deref(),
            Some("blocked_readonly")
        );
        assert_eq!(out.effect, ActionEffect::Refused);
        assert!(exec.dispatched_ops().is_empty());
    }

    #[tokio::test]
    async fn until_timeout_sets_flag() {
        let exec = FakeExecutor::new();
        exec.set_wait_outcome(WaitOutcome::TimedOut);
        let mut p = plan(Mode::Background, vec![Step::new("s1", "wait")]);
        p.until = Some(Condition::ScreenChanged);
        p.timeout_ms = Some(500);
        let out = Engine::run(&p, &exec).await.unwrap();
        assert!(out.timed_out);
        assert_eq!(exec.dispatched_ops(), vec!["wait".to_string()]);
    }

    #[tokio::test]
    async fn until_conditions_propagate_and_match_outcomes() {
        for (cond, outcome, expected_timeout) in [
            (
                Condition::AxContains("Saved".into()),
                WaitOutcome::Matched,
                false,
            ),
            (
                Condition::AxAbsent("Spinner".into()),
                WaitOutcome::TimedOut,
                true,
            ),
            (Condition::ScreenChanged, WaitOutcome::Aborted, false),
            (
                Condition::Vision("dialog".into()),
                WaitOutcome::Matched,
                false,
            ),
        ] {
            let exec = FakeExecutor::new();
            exec.set_wait_outcome(outcome);
            let mut p = plan(Mode::Background, vec![Step::new("s1", "wait")]);
            p.until = Some(cond.clone());
            p.timeout_ms = Some(250);
            let out = Engine::run(&p, &exec).await.unwrap();
            assert_eq!(out.timed_out, expected_timeout, "{cond:?}");
            assert_eq!(exec.conditions(), vec![cond]);
        }
    }

    #[tokio::test]
    async fn receipt_errors_from_dispatch_propagate() {
        let exec = FakeExecutor::new();
        exec.fail_next_dispatch("screen_locked");
        let p = plan(Mode::Background, vec![Step::new("s1", "type")]);
        let err = Engine::run(&p, &exec).await.unwrap_err();
        assert_eq!(err.code, "screen_locked");
    }
}
