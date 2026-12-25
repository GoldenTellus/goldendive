//! `act_together` / `PlanGroup` runtime: 2–5 named-cursor plans run concurrently
//! under per-app lane rules (shared pointer/Excel steps overlap, typing/key/AX
//! index/gestures serialize, draw is refused) with per-cursor failure isolation.

use std::collections::{BTreeMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use crate::engine::{summarize_effect, Engine, PlanOutcome};
use crate::executor::{CoreError, CoreResult, Executor};
use crate::ir::{ActionEffect, PlanGroup};
use crate::policy::RunOptions;

mod lane;

use lane::{LaneArbiter, LaneExecutor};

/// Per-plan deadline when `ActionPlan::timeout_ms` is not set (C-06 executor budget).
pub const DEFAULT_PLAN_TIMEOUT_MS: u64 = 30_000;

/// Group execution options: shared run policy, plan deadline override and reset-all-on-failure.
#[derive(Clone, Copy)]
pub struct GroupOptions<'a> {
    pub run: RunOptions<'a>,
    pub reset_all_on_failure: bool,
    pub plan_timeout_ms: Option<u64>,
}

impl Default for GroupOptions<'_> {
    fn default() -> Self {
        Self {
            run: RunOptions {
                reset_on_finish: false,
                ..RunOptions::default()
            },
            reset_all_on_failure: false,
            plan_timeout_ms: None,
        }
    }
}

/// Outcome for one cursor in a `PlanGroup`.
#[derive(Debug, Clone, PartialEq)]
pub enum PlanResult {
    /// Plan ran to completion (it may still contain refused receipts or `timed_out`).
    Completed(PlanOutcome),
    /// Plan failed with an executor error or exceeded its timeout.
    Failed(CoreError),
}

impl PlanResult {
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Completed(_))
    }
    pub fn outcome(&self) -> Option<&PlanOutcome> {
        match self {
            Self::Completed(outcome) => Some(outcome),
            Self::Failed(_) => None,
        }
    }
    pub fn error(&self) -> Option<&CoreError> {
        match self {
            Self::Completed(_) => None,
            Self::Failed(err) => Some(err),
        }
    }
    /// `until` condition timed out or the whole plan exceeded its deadline.
    pub fn is_timed_out(&self) -> bool {
        match self {
            Self::Completed(outcome) => outcome.timed_out,
            Self::Failed(err) => err.code == "timeout",
        }
    }
}

/// Aggregate result of `Engine::run_group`.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupOutcome {
    /// Per-plan results keyed by `ActionPlan::cursor` (sorted by cursor).
    pub results: BTreeMap<String, PlanResult>,
    /// Cursors in the input plan order (deterministic report ordering).
    pub order: Vec<String>,
    /// Aggregate effect across all plans; any failed/timed-out/refused plan wins.
    pub effect: ActionEffect,
    /// Cursors whose plan returned an error or exceeded its deadline.
    pub failed: Vec<String>,
    /// Cursors whose plan timed out (either `until` or plan deadline).
    pub timed_out: Vec<String>,
}

impl GroupOutcome {
    pub fn result(&self, cursor: &str) -> Option<&PlanResult> {
        self.results.get(cursor)
    }
}

type PlanFuture<'a> = Pin<Box<dyn Future<Output = PlanResult> + 'a>>;

impl Engine {
    /// Execute a `PlanGroup`: 2–5 plans with unique non-empty cursors.
    ///
    /// Plans run concurrently under [`LaneArbiter`] (see module docs). Failures
    /// and timeouts are isolated per cursor; results are returned keyed by cursor.
    pub async fn run_group(group: &PlanGroup, exec: &dyn Executor) -> CoreResult<GroupOutcome> {
        Self::run_group_with(group, exec, &GroupOptions::default()).await
    }

    /// Execute a `PlanGroup` with shared run hooks, deadline override and optional reset-all rollback.
    pub async fn run_group_with(
        group: &PlanGroup,
        exec: &dyn Executor,
        opts: &GroupOptions<'_>,
    ) -> CoreResult<GroupOutcome> {
        validate_group(group)?;
        let arbiter = LaneArbiter::new();
        let mut futures: Vec<PlanFuture<'_>> = Vec::with_capacity(group.plans.len());
        for plan in &group.plans {
            let lane = LaneExecutor::new(exec, &arbiter);
            let timeout_ms = plan
                .timeout_ms
                .or(opts.plan_timeout_ms)
                .unwrap_or(DEFAULT_PLAN_TIMEOUT_MS);
            let run_opts = opts.run;
            futures.push(Box::pin(async move {
                let deadline = Duration::from_millis(timeout_ms);
                let result =
                    tokio::time::timeout(deadline, Engine::run_with(plan, &lane, &run_opts)).await;
                let outcome = match result {
                    Ok(Ok(outcome)) => PlanResult::Completed(outcome),
                    Ok(Err(err)) => PlanResult::Failed(err),
                    Err(_) => PlanResult::Failed(CoreError::new(
                        "timeout",
                        format!("plan {} exceeded {}ms", plan.plan_id, timeout_ms),
                    )),
                };
                // Each executor request ends with reset(); bound it so a stuck reset
                // cannot hang the group either.
                let _ = tokio::time::timeout(deadline, lane.reset_plan(plan.app.as_deref())).await;
                outcome
            }));
        }
        let settled = join_all(futures).await;
        let mut results = BTreeMap::new();
        let mut order = Vec::with_capacity(group.plans.len());
        for (plan, result) in group.plans.iter().zip(settled) {
            let cursor = plan.cursor.clone().unwrap_or_default();
            order.push(cursor.clone());
            results.insert(cursor, result);
        }
        let effect = aggregate_effect(&results);
        let failed: Vec<String> = results
            .iter()
            .filter(|(_, result)| !result.is_ok())
            .map(|(cursor, _)| cursor.clone())
            .collect();
        let timed_out: Vec<String> = results
            .iter()
            .filter(|(_, result)| result.is_timed_out())
            .map(|(cursor, _)| cursor.clone())
            .collect();
        let any_aborted = results
            .values()
            .any(|result| matches!(result, PlanResult::Completed(outcome) if outcome.aborted));
        if opts.reset_all_on_failure
            && (!failed.is_empty()
                || !timed_out.is_empty()
                || any_aborted
                || effect == ActionEffect::Refused)
        {
            exec.reset(None).await;
        }
        Ok(GroupOutcome {
            results,
            order,
            effect,
            failed,
            timed_out,
        })
    }
}

fn validate_group(group: &PlanGroup) -> CoreResult<()> {
    if !(2..=5).contains(&group.plans.len()) {
        return Err(CoreError::new(
            "invalid_args",
            "plans must contain 2-5 act plans",
        ));
    }
    let mut seen = HashSet::new();
    for plan in &group.plans {
        let cursor = plan.cursor.as_deref().unwrap_or("").trim();
        if cursor.is_empty() {
            return Err(CoreError::new(
                "invalid_args",
                "each plan needs a non-empty cursor name",
            ));
        }
        if !seen.insert(cursor) {
            return Err(CoreError::new(
                "invalid_args",
                "each plan needs a unique cursor name",
            ));
        }
    }
    Ok(())
}

fn aggregate_effect(results: &BTreeMap<String, PlanResult>) -> ActionEffect {
    let mut receipts = Vec::new();
    let mut any_failed = false;
    for result in results.values() {
        match result {
            PlanResult::Completed(outcome) => receipts.extend(outcome.receipts.iter().cloned()),
            PlanResult::Failed(_) => any_failed = true,
        }
    }
    let effect = summarize_effect(&receipts);
    if any_failed || effect == ActionEffect::Refused {
        ActionEffect::Refused
    } else {
        effect
    }
}

async fn join_all(mut futures: Vec<PlanFuture<'_>>) -> Vec<PlanResult> {
    let mut done: Vec<Option<PlanResult>> = futures.iter().map(|_| None).collect();
    let mut remaining = futures.len();
    std::future::poll_fn(|cx: &mut Context<'_>| {
        for (i, future) in futures.iter_mut().enumerate() {
            if done[i].is_some() {
                continue;
            }
            if let Poll::Ready(value) = future.as_mut().poll(cx) {
                done[i] = Some(value);
                remaining -= 1;
            }
        }
        if remaining == 0 {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    done.into_iter()
        .map(|result| result.expect("all plans settled"))
        .collect()
}
