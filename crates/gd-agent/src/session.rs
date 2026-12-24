//! Fake-first AgentSession loop: planner lines -> line parser -> Action IR -> Engine.

use crate::budget::{AgentBudget, BudgetState};
use gd_core::{
    parsed_to_plan, ActionEffect, ActionPlan, Executor, LineParser, ParsedLine, Receipt,
};

pub use crate::session_types::{PlanRequest, Planner, SessionConfig, SessionOutcome, StopReason};

fn text_arg(args: &serde_json::Value) -> Option<String> {
    args.get("text")
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

fn plan_signature(plan: &ActionPlan) -> String {
    plan.steps
        .iter()
        .map(|s| format!("{}:{}", s.op, s.args))
        .collect::<Vec<_>>()
        .join("|")
}

/// Run planner turns until `done`, a budget stop, or an error.
pub async fn run_session(
    planner: &mut dyn Planner,
    exec: &dyn Executor,
    instruction: &str,
    cfg: &SessionConfig,
) -> SessionOutcome {
    let mut budget = AgentBudget::new(cfg.limits);
    let mut feedback = String::new();
    let mut said = Vec::new();
    let mut done_text = None;
    let mut receipts = Vec::new();
    let mut effect = ActionEffect::Unverifiable;
    let mut turns = 0u8;
    loop {
        let request = PlanRequest {
            instruction,
            turn: turns,
            feedback: &feedback,
        };
        let reply = match planner.plan(&request) {
            Ok(r) => r,
            Err(e) => {
                return outcome(
                    turns,
                    said,
                    done_text,
                    receipts,
                    effect,
                    StopReason::PlannerError(e),
                )
            }
        };
        turns = turns.saturating_add(1);
        let mut parser = LineParser::new(cfg.width, cfg.height);
        let parsed = parser.feed(&format!("{reply}\n"), None);
        let mut commands_only: Vec<ParsedLine> = Vec::new();
        let mut turn_done = None;
        for item in &parsed {
            match item {
                ParsedLine::Command(c) => {
                    if c.verb == "say" {
                        if let Some(t) = text_arg(&c.args) {
                            said.push(t);
                        }
                    }
                    if c.verb == "done" {
                        turn_done = Some(text_arg(&c.args).unwrap_or_default());
                    }
                    commands_only.push(item.clone());
                }
                ParsedLine::Rejected(_) => commands_only.push(item.clone()),
            }
        }
        if commands_only.is_empty() {
            let state = budget.record_turn(None);
            if let Some(stop) = stop_for_budget(state) {
                return outcome(turns, said, done_text, receipts, effect, stop);
            }
            feedback = "no commands produced; output one command per line".into();
            continue;
        }
        let mut plan = match parsed_to_plan(format!("turn-{turns}"), cfg.mode, &commands_only, None)
        {
            Ok(p) => p,
            Err(e) => {
                return outcome(
                    turns,
                    said,
                    done_text,
                    receipts,
                    effect,
                    StopReason::MappingError {
                        reason: e.reason,
                        index: e.command_index,
                    },
                )
            }
        };
        plan.timeout_ms = cfg.timeout_ms;
        let run = match gd_core::Engine::run(&plan, exec).await {
            Ok(out) => out,
            Err(e) => {
                return outcome(
                    turns,
                    said,
                    done_text,
                    receipts,
                    effect,
                    StopReason::ExecutorError(format!("{}: {}", e.code, e.message)),
                )
            }
        };
        effect = run.effect;
        receipts.extend(run.receipts);
        feedback = summary_feedback(&plan, effect, run.timed_out);
        if let Some(d) = turn_done {
            done_text = Some(d);
            return outcome(turns, said, done_text, receipts, effect, StopReason::Done);
        }
        if run.timed_out {
            feedback.push_str("; wait timed out");
        }
        let signature = if effect == ActionEffect::Confirmed {
            None
        } else {
            Some(plan_signature(&plan))
        };
        if let Some(stop) = stop_for_budget(budget.record_turn(signature.as_deref())) {
            return outcome(turns, said, done_text, receipts, effect, stop);
        }
    }
}

fn stop_for_budget(state: BudgetState) -> Option<StopReason> {
    match state {
        BudgetState::Continue => None,
        BudgetState::Stall => Some(StopReason::Stall),
        BudgetState::Cycle => Some(StopReason::Cycle),
        BudgetState::TurnLimit => Some(StopReason::TurnLimit),
    }
}

fn summary_feedback(plan: &ActionPlan, effect: ActionEffect, timed_out: bool) -> String {
    format!(
        "turn effect: {effect:?}; steps: {}; timed_out: {timed_out}; previous: {}",
        plan.steps.len(),
        plan.plan_id
    )
}

fn outcome(
    turns: u8,
    said: Vec<String>,
    done: Option<String>,
    receipts: Vec<Receipt>,
    effect: ActionEffect,
    stop: StopReason,
) -> SessionOutcome {
    SessionOutcome {
        turns,
        said,
        done,
        receipts,
        effect,
        stop,
    }
}
