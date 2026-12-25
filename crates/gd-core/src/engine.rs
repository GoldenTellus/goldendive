//! Engine: execute ActionPlan steps honoring modes, safety, waits, budgets and receipts.

use crate::executor::{CoreResult, Executor};
use crate::ir::{ActionEffect, ActionPlan, Receipt};
use crate::policy::{EngineEvent, RunOptions};

mod action;
mod checks;
mod run;
mod step;
mod waits;

#[derive(Debug, Clone, PartialEq)]
pub struct PlanOutcome {
    pub receipts: Vec<Receipt>,
    pub effect: ActionEffect,
    pub timed_out: bool,
    pub aborted: bool,
    pub steps_run: usize,
    pub events: Vec<EngineEvent>,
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
    /// Execute a plan with default policy (no retries, local safety decider, fail-closed drive).
    pub async fn run(plan: &ActionPlan, exec: &dyn Executor) -> CoreResult<PlanOutcome> {
        Self::run_with(plan, exec, &RunOptions::default()).await
    }

    /// Execute a plan with explicit hooks (events, cancel, approvals, secrets, egress, budgets).
    pub async fn run_with(
        plan: &ActionPlan,
        exec: &dyn Executor,
        opts: &RunOptions<'_>,
    ) -> CoreResult<PlanOutcome> {
        run::run_plan(plan, exec, opts).await
    }
}

#[cfg(test)]
mod tests;
