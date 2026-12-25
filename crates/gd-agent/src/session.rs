//! Agent session loop: planner turns -> line/tool parsing -> Action IR -> Engine,
//! with thread projection, steering, approval, stale-capture feedback and events.

use std::sync::Arc;
use std::time::Duration;

use gd_core::{
    parsed_to_plan, ActionEffect, ActionPlan, AppAllowlist, CancelToken as CoreCancelToken,
    ConsentHook, Engine, EngineEvent, EventSink, Executor, LineParser, ParsedLine, Receipt,
    RunOptions, SecretSource, Step,
};
use gd_model::{StopReason as ModelStopReason, ToolCall, Usage};
use gd_safety::{Approval, ConfirmDecision, ConfirmRequest, Platform, RiskDecider};

use crate::budget::{AgentBudget, BudgetState};
use crate::closing::can_close;
use crate::control::SessionHandle;
use crate::events::{AgentEvent, AgentEventSink, NoopAgentEvents};
use crate::planner::{
    accumulate_usage, AgentPlanner, PlannerContext, PlannerError, SyncPlannerAdapter,
};
pub use crate::session_types::{PlanRequest, Planner, SessionConfig, SessionOutcome, StopReason};
use crate::thread::{Message, Thread};
use crate::tools::tool_call_to_line;

/// Optional hooks for a session run (all fail-closed by default).
#[derive(Clone, Copy)]
pub struct SessionOptions<'a> {
    pub events: Option<&'a dyn AgentEventSink>,
    pub approval: Option<&'a dyn Approval>,
    pub drive_consent: Option<&'a dyn ConsentHook>,
    pub secrets: Option<&'a dyn SecretSource>,
    pub decider: Option<&'a dyn RiskDecider>,
    pub app_allowlist: Option<&'a dyn AppAllowlist>,
    pub platform: Option<Platform>,
    /// Per-turn planner deadline (aborts the provider stream on expiry).
    pub planner_timeout_ms: Option<u64>,
    /// Attach the current executor frame to each plan for stale-capture detection.
    pub capture_frame: bool,
    pub step_retries: u32,
    pub retry_backoff_ms: u64,
}

impl Default for SessionOptions<'_> {
    fn default() -> Self {
        Self {
            events: None,
            approval: None,
            drive_consent: None,
            secrets: None,
            decider: None,
            app_allowlist: None,
            platform: None,
            planner_timeout_ms: None,
            capture_frame: true,
            step_retries: 0,
            retry_backoff_ms: 0,
        }
    }
}

/// Persistent thread, control handle and accumulated usage across resumed runs.
#[derive(Debug, Clone)]
pub struct SessionState {
    pub thread: Thread,
    pub handle: SessionHandle,
    pub usage: Usage,
    pub turn_count: u8,
}

impl Default for SessionState {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionState {
    pub fn new() -> Self {
        Self {
            thread: Thread::new(),
            handle: SessionHandle::new(),
            usage: Usage::default(),
            turn_count: 0,
        }
    }
    pub fn with_thread(thread: Thread) -> Self {
        Self {
            thread,
            ..Self::new()
        }
    }
    pub fn with_handle(handle: SessionHandle) -> Self {
        Self {
            handle,
            ..Self::new()
        }
    }
    pub fn with_max_context_tokens(mut self, tokens: usize) -> Self {
        self.thread.max_context_tokens = tokens;
        self
    }
    /// Merge another thread into this run's thread and emit a merge event.
    pub fn merge_thread(&mut self, other: &Thread, events: Option<&dyn AgentEventSink>) -> usize {
        let added = self.thread.merge_from(other);
        if let Some(sink) = events {
            sink.emit(&AgentEvent::ThreadMerged {
                added,
                total: self.thread.messages().len(),
            });
        }
        added
    }
}

/// Run a legacy synchronous planner through the shared session flow.
pub async fn run_session(
    planner: &mut dyn Planner,
    exec: &dyn Executor,
    instruction: &str,
    cfg: &SessionConfig,
) -> SessionOutcome {
    let mut adapter = SyncPlannerAdapter::new(planner);
    let mut state = SessionState::new();
    let opts = SessionOptions {
        capture_frame: false,
        ..SessionOptions::default()
    };
    run_session_state(&mut adapter, exec, instruction, cfg, &mut state, &opts).await
}

/// Run an async planner with a fresh thread/state.
pub async fn run_session_with(
    planner: &mut dyn AgentPlanner,
    exec: &dyn Executor,
    instruction: &str,
    cfg: &SessionConfig,
    opts: &SessionOptions<'_>,
) -> SessionOutcome {
    let mut state = SessionState::new();
    run_session_state(planner, exec, instruction, cfg, &mut state, opts).await
}

/// Run planner turns until `done`, a budget stop, abort, refusal or an error.
pub async fn run_session_state(
    planner: &mut dyn AgentPlanner,
    exec: &dyn Executor,
    instruction: &str,
    cfg: &SessionConfig,
    state: &mut SessionState,
    opts: &SessionOptions<'_>,
) -> SessionOutcome {
    let mut budget = AgentBudget::new(cfg.limits);
    let mut feedback = String::new();
    let mut said = Vec::new();
    let mut done_text = None;
    let mut receipts = Vec::new();
    let mut effect = ActionEffect::Unverifiable;
    let mut turns = 0u8;
    let noop = NoopAgentEvents;
    let sink: &dyn AgentEventSink = opts.events.unwrap_or(&noop);

    if !instruction.trim().is_empty()
        && !state
            .thread
            .messages()
            .iter()
            .any(|m| m.role == crate::thread::Role::User && m.content == instruction)
    {
        push_message(state, sink, Message::user(instruction), state.turn_count);
    }

    let stop = loop {
        if state.handle.is_aborted() {
            break StopReason::Aborted;
        }

        // Steering inputs are consumed FIFO; the primary instruction is never overwritten.
        let mut steer_note: Option<String> = None;
        while let Some(steer) = state.handle.pop_steer() {
            let turn = state.turn_count;
            sink.emit(&AgentEvent::Steer {
                turn,
                text: steer.clone(),
            });
            push_message(state, sink, Message::user(steer.clone()), turn);
            steer_note = Some(match steer_note {
                Some(previous) => format!("{previous}; {steer}"),
                None => steer,
            });
        }
        let request_feedback = match &steer_note {
            Some(steer) if feedback.is_empty() => format!("steer: {steer}"),
            Some(steer) => format!("{feedback}; steer: {steer}"),
            None => feedback.clone(),
        };

        let turn_index = state.turn_count;
        let projection = state
            .thread
            .projection_report(state.thread.max_context_tokens);
        sink.emit(&AgentEvent::Projection {
            turn: turn_index,
            budget_tokens: projection.budget_tokens,
            used_tokens: projection.used_tokens,
            kept: projection.messages.len(),
            dropped: projection.dropped,
        });
        let request = PlanRequest {
            instruction,
            turn: turn_index,
            feedback: &request_feedback,
        };
        sink.emit(&AgentEvent::PlannerStarted {
            turn: turn_index,
            instruction: instruction.to_string(),
            mode: Some(cfg.mode),
        });
        let cancel = state.handle.model_cancel();
        let planned = {
            let ctx = PlannerContext {
                request: &request,
                messages: &projection.messages,
                events: sink,
                cancel: &cancel,
                mode: Some(cfg.mode),
                width: cfg.width,
                height: cfg.height,
            };
            match opts.planner_timeout_ms {
                Some(ms) => {
                    match tokio::time::timeout(Duration::from_millis(ms), planner.plan_turn(ctx))
                        .await
                    {
                        Ok(result) => result,
                        Err(_) => {
                            cancel.cancel();
                            sink.emit(&AgentEvent::Error {
                                turn: Some(turn_index),
                                message: format!("planner timed out after {ms} ms"),
                            });
                            break StopReason::PlannerTimeout;
                        }
                    }
                }
                None => planner.plan_turn(ctx).await,
            }
        };
        if state.handle.is_aborted() {
            break StopReason::Aborted;
        }
        let reply = match planned {
            Ok(reply) => reply,
            Err(error) => {
                let stop = match error {
                    PlannerError::Cancelled => StopReason::Aborted,
                    PlannerError::Timeout => StopReason::PlannerTimeout,
                    PlannerError::Refused(message) => StopReason::Refused(message),
                    other => {
                        let message = other.to_string();
                        sink.emit(&AgentEvent::Error {
                            turn: Some(turn_index),
                            message: message.clone(),
                        });
                        StopReason::PlannerError(message)
                    }
                };
                break stop;
            }
        };
        turns = turns.saturating_add(1);
        state.turn_count = state.turn_count.saturating_add(1);

        if let Some(usage) = reply.usage {
            state.usage = accumulate_usage(state.usage, usage);
            sink.emit(&AgentEvent::Usage {
                turn: turn_index,
                usage,
                total: state.usage,
            });
        }
        sink.emit(&AgentEvent::PlannerFinished {
            turn: turn_index,
            text_chars: reply.text.chars().count(),
            tool_calls: reply.tool_calls.len(),
            usage: reply.usage,
            stop_reason: reply.stop_reason.clone(),
        });
        let output_truncated = matches!(reply.stop_reason, Some(ModelStopReason::MaxTokens));

        let assistant_visible = !reply.text.trim().is_empty();
        let has_tool_calls = !reply.tool_calls.is_empty();
        let empty_nudge = if !assistant_visible && !has_tool_calls {
            let nudge = state.handle.after_assistant("");
            if let Some(text) = &nudge {
                sink.emit(&AgentEvent::EmptyNudge {
                    turn: turn_index,
                    text: text.clone(),
                });
            }
            nudge
        } else {
            state.handle.after_assistant("x");
            None
        };
        if assistant_visible || has_tool_calls {
            let message = Message {
                tool_calls: reply.tool_calls.clone(),
                ..Message::assistant(reply.text.clone())
            };
            push_message(state, sink, message, turn_index);
        }

        // Parse structured tool calls first, then line DSL text, through the same LineParser.
        let mut parser = LineParser::new(cfg.width, cfg.height);
        let mut commands_only: Vec<ParsedLine> = Vec::new();
        let mut bindings: Vec<ToolBinding> = Vec::new();
        let mut malformed_errors: Vec<String> = Vec::new();
        for call in &reply.tool_calls {
            match tool_call_to_line(call) {
                Ok(line) => {
                    let parsed = parser.feed(&format!("{line}\n"), None);
                    let rejected = parsed.iter().find_map(|item| match item {
                        ParsedLine::Rejected(rejected) => Some(rejected.reason.clone()),
                        ParsedLine::Command(_) => None,
                    });
                    let commands: Vec<&ParsedLine> = parsed
                        .iter()
                        .filter(|item| matches!(item, ParsedLine::Command(_)))
                        .collect();
                    if let Some(reason) = rejected {
                        let error = format!("invalid arguments: {reason}");
                        sink.emit(&AgentEvent::ToolCallMalformed {
                            turn: turn_index,
                            id: call.id.clone(),
                            name: call.name.clone(),
                            error: error.clone(),
                        });
                        malformed_errors.push(format!("tool `{}`: {error}", call.name));
                        bindings.push(ToolBinding {
                            call: call.clone(),
                            step_ids: Vec::new(),
                            error: Some(error),
                        });
                    } else if commands.is_empty() {
                        let error = "produced no command".to_string();
                        sink.emit(&AgentEvent::ToolCallMalformed {
                            turn: turn_index,
                            id: call.id.clone(),
                            name: call.name.clone(),
                            error: error.clone(),
                        });
                        malformed_errors.push(format!("tool `{}`: {error}", call.name));
                        bindings.push(ToolBinding {
                            call: call.clone(),
                            step_ids: Vec::new(),
                            error: Some(error),
                        });
                    } else {
                        let step_ids = parsed
                            .iter()
                            .filter_map(|item| match item {
                                ParsedLine::Command(command) => Some(format!("s{}", command.index)),
                                ParsedLine::Rejected(_) => None,
                            })
                            .collect();
                        bindings.push(ToolBinding {
                            call: call.clone(),
                            step_ids,
                            error: None,
                        });
                        commands_only.extend(parsed);
                    }
                }
                Err(error) => {
                    sink.emit(&AgentEvent::ToolCallMalformed {
                        turn: turn_index,
                        id: call.id.clone(),
                        name: call.name.clone(),
                        error: error.clone(),
                    });
                    malformed_errors.push(format!("tool `{}`: {error}", call.name));
                    bindings.push(ToolBinding {
                        call: call.clone(),
                        step_ids: Vec::new(),
                        error: Some(error),
                    });
                }
            }
        }
        if !reply.text.is_empty() {
            let mut text = reply.text.clone();
            if !text.ends_with('\n') {
                text.push('\n');
            }
            commands_only.extend(parser.feed(&text, None));
        }

        let mut turn_done = None;
        for item in &commands_only {
            if let ParsedLine::Command(command) = item {
                if command.verb == "say" {
                    if let Some(text) = text_arg(&command.args) {
                        said.push(text);
                    }
                }
                if command.verb == "done" {
                    turn_done = Some(text_arg(&command.args).unwrap_or_default());
                }
            }
        }

        if commands_only.is_empty() {
            push_tool_results(state, sink, turn_index, &bindings, &[]);
            let budget_state = budget.record_turn(None);
            if let Some(stop) = stop_for_budget(budget_state) {
                break stop;
            }
            feedback = if !malformed_errors.is_empty() {
                format!("malformed tool calls: {}", malformed_errors.join("; "))
            } else if output_truncated {
                "model output hit max_tokens before producing commands; shorten the plan".into()
            } else if let Some(nudge) = empty_nudge {
                nudge
            } else {
                "no commands produced; output one command per line".into()
            };
            sink.emit(&AgentEvent::Feedback {
                turn: turn_index,
                text: feedback.clone(),
            });
            continue;
        }

        let mut plan = match parsed_to_plan(format!("turn-{turns}"), cfg.mode, &commands_only, None)
        {
            Ok(plan) => plan,
            Err(error) => {
                break StopReason::MappingError {
                    reason: error.reason,
                    index: error.command_index,
                };
            }
        };
        plan.timeout_ms = cfg.timeout_ms;
        if opts.capture_frame && !plan.steps.is_empty() {
            match exec.frame(None).await {
                Ok(frame) => plan.frame = Some(gd_core::coords::frame_ref_from_frame(&frame)),
                Err(error) => sink.emit(&AgentEvent::Error {
                    turn: Some(turn_index),
                    message: format!("frame capture failed: {}", error.message),
                }),
            }
        }

        let engine_sink = EngineSink {
            turn: turn_index,
            events: sink,
        };
        let approval_wrapper = opts.approval.map(|inner| EmittingApproval {
            turn: turn_index,
            inner,
            events: sink,
        });
        let consent_wrapper = opts.drive_consent.map(|inner| EmittingConsent {
            turn: turn_index,
            inner,
            events: sink,
        });
        let core_cancel = Arc::new(CoreCancelToken::new());
        state.handle.set_core_cancel(Arc::clone(&core_cancel));
        let default_opts = RunOptions::default();
        let run_opts = RunOptions {
            events: Some(&engine_sink),
            cancel: Some(&core_cancel),
            approval: approval_wrapper
                .as_ref()
                .map(|wrapper| wrapper as &dyn Approval),
            drive_consent: consent_wrapper
                .as_ref()
                .map(|wrapper| wrapper as &dyn ConsentHook),
            secrets: opts.secrets,
            decider: opts.decider,
            app_allowlist: opts.app_allowlist,
            platform: opts.platform.unwrap_or(default_opts.platform),
            step_retries: opts.step_retries,
            retry_backoff_ms: opts.retry_backoff_ms,
            ..default_opts
        };
        let run = match Engine::run_with(&plan, exec, &run_opts).await {
            Ok(outcome) => outcome,
            Err(error) => {
                state.handle.clear_core_cancel();
                sink.emit(&AgentEvent::Error {
                    turn: Some(turn_index),
                    message: format!("executor error: {}", error.message),
                });
                break StopReason::ExecutorError(format!("{}: {}", error.code, error.message));
            }
        };
        state.handle.clear_core_cancel();
        effect = run.effect;
        receipts.extend(run.receipts.iter().cloned());
        for receipt in &run.receipts {
            sink.emit(&AgentEvent::Receipt {
                turn: turn_index,
                receipt: receipt.clone(),
            });
        }
        if run.aborted || state.handle.is_aborted() {
            break StopReason::Aborted;
        }
        push_tool_results(state, sink, turn_index, &bindings, &run.receipts);

        if let Some(stop) = refusal_stop(&run.receipts) {
            break stop;
        }
        let stale = has_stale_capture(&run.receipts);
        feedback = summary_feedback(&plan, effect, run.timed_out, &run.receipts);
        if stale {
            feedback.push_str("; stale capture: observe again and retry with fresh coordinates");
        }
        if run.timed_out {
            feedback.push_str("; wait timed out");
        }
        if !malformed_errors.is_empty() {
            feedback.push_str(&format!(
                "; malformed tool calls: {}",
                malformed_errors.join("; ")
            ));
        }
        if output_truncated {
            feedback.push_str("; stop reason max_tokens");
        }
        sink.emit(&AgentEvent::Feedback {
            turn: turn_index,
            text: feedback.clone(),
        });

        if let Some(done) = turn_done {
            if !stale && malformed_errors.is_empty() {
                done_text = Some(done);
                emit_closing(sink, turn_index, &run.receipts, true);
                break StopReason::Done;
            }
        }
        let signature = if effect == ActionEffect::Confirmed {
            None
        } else {
            Some(plan_signature(&plan))
        };
        if let Some(stop) = stop_for_budget(budget.record_turn(signature.as_deref())) {
            break stop;
        }
    };

    sink.emit(&AgentEvent::Stopped {
        turn: state.turn_count,
        reason: stop.clone(),
    });
    session_outcome(turns, said, done_text, receipts, effect, state.usage, stop)
}

#[derive(Debug)]
struct ToolBinding {
    call: ToolCall,
    step_ids: Vec<String>,
    error: Option<String>,
}

struct EngineSink<'a> {
    turn: u8,
    events: &'a dyn AgentEventSink,
}

impl EventSink for EngineSink<'_> {
    fn emit(&self, event: &EngineEvent) {
        self.events.emit(&AgentEvent::Engine {
            turn: self.turn,
            event: event.clone(),
        });
    }
}

struct EmittingApproval<'a> {
    turn: u8,
    inner: &'a dyn Approval,
    events: &'a dyn AgentEventSink,
}

impl Approval for EmittingApproval<'_> {
    fn confirm(&self, request: &ConfirmRequest) -> ConfirmDecision {
        self.events.emit(&AgentEvent::ApprovalRequested {
            turn: self.turn,
            summary: request.summary.clone(),
        });
        let decision = self.inner.confirm(request);
        self.events.emit(&AgentEvent::ApprovalDecision {
            turn: self.turn,
            decision,
        });
        decision
    }
}

struct EmittingConsent<'a> {
    turn: u8,
    inner: &'a dyn ConsentHook,
    events: &'a dyn AgentEventSink,
}

impl ConsentHook for EmittingConsent<'_> {
    fn consent_plan(&self, plan: &ActionPlan) -> bool {
        self.inner.consent_plan(plan)
    }
    fn confirm_step(&self, plan: &ActionPlan, step: &Step, reason: &str) -> ConfirmDecision {
        let summary = format!(
            "{} in {} ({reason})",
            step.op,
            plan.app.as_deref().unwrap_or("desktop")
        );
        self.events.emit(&AgentEvent::ApprovalRequested {
            turn: self.turn,
            summary,
        });
        let decision = self.inner.confirm_step(plan, step, reason);
        self.events.emit(&AgentEvent::ApprovalDecision {
            turn: self.turn,
            decision,
        });
        decision
    }
}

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

fn stop_for_budget(state: BudgetState) -> Option<StopReason> {
    match state {
        BudgetState::Continue => None,
        BudgetState::Stall => Some(StopReason::Stall),
        BudgetState::Cycle => Some(StopReason::Cycle),
        BudgetState::TurnLimit => Some(StopReason::TurnLimit),
    }
}

fn summary_feedback(
    plan: &ActionPlan,
    effect: ActionEffect,
    timed_out: bool,
    receipts: &[Receipt],
) -> String {
    let mut out = format!(
        "turn effect: {effect:?}; steps: {}; timed_out: {timed_out}; previous: {}",
        plan.steps.len(),
        plan.plan_id
    );
    let errors: Vec<String> = receipts
        .iter()
        .filter_map(|receipt| {
            receipt
                .error_code
                .as_deref()
                .map(|code| match receipt.hint.as_deref() {
                    Some(hint) if !hint.is_empty() => format!("{code}: {hint}"),
                    _ => code.to_string(),
                })
        })
        .collect();
    if !errors.is_empty() {
        out.push_str(&format!("; errors: {}", errors.join(", ")));
    }
    out
}

fn refusal_stop(receipts: &[Receipt]) -> Option<StopReason> {
    for receipt in receipts {
        let code = receipt.error_code.as_deref().unwrap_or("");
        let reason = receipt.hint.clone().unwrap_or_else(|| code.to_string());
        match code {
            "blocked_safety" | "blocked_readonly" | "app_not_allowed" => {
                return Some(StopReason::SafetyDenied(reason));
            }
            "confirmation_denied"
            | "confirmation_timeout"
            | "confirmation_withdrawn"
            | "confirmation_required"
            | "drive_consent_required"
            | "drive_consent_denied" => {
                return Some(StopReason::ApprovalDenied(reason));
            }
            _ => {}
        }
    }
    None
}

fn has_stale_capture(receipts: &[Receipt]) -> bool {
    receipts.iter().any(|receipt| {
        matches!(
            receipt.error_code.as_deref(),
            Some("stale_context" | "stale_target")
        ) || receipt
            .hint
            .as_deref()
            .is_some_and(|hint| hint.contains("stale "))
    })
}

fn push_message(state: &mut SessionState, sink: &dyn AgentEventSink, message: Message, turn: u8) {
    sink.emit(&AgentEvent::ThreadMessage {
        turn,
        role: message.role,
        content: message.content.clone(),
        tokens: message.tokens,
        tool_call_id: message.tool_call_id.clone(),
        tool_call_count: message.tool_calls.len(),
    });
    state.thread.push(message);
}

fn push_tool_results(
    state: &mut SessionState,
    sink: &dyn AgentEventSink,
    turn: u8,
    bindings: &[ToolBinding],
    receipts: &[Receipt],
) {
    for binding in bindings {
        let content = if let Some(error) = &binding.error {
            serde_json::json!({"ok": false, "error": error}).to_string()
        } else {
            let receipt = binding.step_ids.iter().find_map(|step_id| {
                receipts
                    .iter()
                    .find(|receipt| receipt.step_id.as_deref() == Some(step_id.as_str()))
            });
            match receipt {
                Some(receipt) => serde_json::json!({
                    "ok": receipt.ok,
                    "effect": receipt.effect,
                    "error_code": receipt.error_code,
                    "hint": receipt.hint,
                    "route": receipt.route,
                })
                .to_string(),
                None => serde_json::json!({
                    "ok": false,
                    "error": "tool step produced no receipt"
                })
                .to_string(),
            }
        };
        let message = Message::tool(binding.call.id.clone(), binding.call.name.clone(), content);
        push_message(state, sink, message, turn);
    }
}

fn emit_closing(sink: &dyn AgentEventSink, turn: u8, receipts: &[Receipt], has_done_message: bool) {
    let all_ok = !receipts.is_empty() && receipts.iter().all(|receipt| receipt.ok);
    let confirmed = receipts
        .iter()
        .find(|receipt| receipt.effect == ActionEffect::Confirmed);
    let confirmed_readback = confirmed.is_some();
    let may_finish_early = can_close(confirmed_readback, all_ok, has_done_message, confirmed);
    sink.emit(&AgentEvent::Closing {
        turn,
        all_ok,
        has_done_message,
        confirmed_readback,
        may_finish_early,
    });
}

fn session_outcome(
    turns: u8,
    said: Vec<String>,
    done: Option<String>,
    receipts: Vec<Receipt>,
    effect: ActionEffect,
    usage: Usage,
    stop: StopReason,
) -> SessionOutcome {
    SessionOutcome {
        turns,
        said,
        done,
        receipts,
        effect,
        usage,
        stop,
    }
}
