mod support;

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use gd_agent::{
    run_session_state, run_session_with, AgentEvent, CollectAgentEvents, FakePlanner,
    FakeProviderPlanner, ModelPlanner, ModelPlannerConfig, PlannerError, PlannerReply, Role,
    SessionConfig, SessionHandle, SessionOptions, SessionState, StopReason, Thread,
};
use gd_core::{
    ActionPlan, CommandSink, CoreResult, Executor, FakeExecutor, Frame, FrameSource, Observation,
    QuerySource, Receipt, Step, WaitOutcome,
};
use gd_model::{
    EgressPolicy, FakeProvider, ProviderClient, ProviderEndpoint, ProviderKind, ProviderOptions,
    SecretString, StopReason as ModelStopReason, ToolCall, Usage,
};
use gd_protocol::Mode;
use gd_safety::{Approval, ConfirmDecision, ConfirmRequest};
use support::*;

fn bg_cfg() -> SessionConfig {
    SessionConfig {
        mode: Mode::Background,
        width: Some(1280),
        height: Some(800),
        limits: Default::default(),
        timeout_ms: Some(1000),
    }
}

struct FixedApproval {
    decision: ConfirmDecision,
    calls: AtomicUsize,
}

impl FixedApproval {
    fn new(decision: ConfirmDecision) -> Self {
        Self {
            decision,
            calls: AtomicUsize::new(0),
        }
    }
}

impl Approval for FixedApproval {
    fn confirm(&self, _request: &ConfirmRequest) -> ConfirmDecision {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.decision
    }
}

/// Executor whose frame sequence advances after the session captures it, so the
/// engine refresh observes stale context on turn 0 and fresh context on turn 1.
struct StaleExecutor {
    frame_calls: AtomicUsize,
    dispatched: Mutex<Vec<String>>,
}

impl StaleExecutor {
    fn new() -> Self {
        Self {
            frame_calls: AtomicUsize::new(0),
            dispatched: Mutex::new(Vec::new()),
        }
    }
    fn dispatched_ops(&self) -> Vec<String> {
        self.dispatched.lock().expect("lock").clone()
    }
}

impl FrameSource for StaleExecutor {
    fn frame<'life0, 'life1, 'async_trait>(
        &'life0 self,
        _app: Option<&'life1 str>,
    ) -> Pin<Box<dyn Future<Output = CoreResult<Frame>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move {
            let call = self.frame_calls.fetch_add(1, Ordering::SeqCst);
            let seq = if call == 0 { 1 } else { 2 };
            Ok(Frame {
                seq,
                width: 1280,
                height: 800,
                hash: "h1".into(),
                capture_id: Some(format!("c{seq}")),
            })
        })
    }

    fn hash<'life0, 'life1, 'async_trait>(
        &'life0 self,
        _app: Option<&'life1 str>,
    ) -> Pin<Box<dyn Future<Output = CoreResult<String>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move { Ok("h1".to_string()) })
    }
}

impl QuerySource for StaleExecutor {
    fn observe<'life0, 'life1, 'async_trait>(
        &'life0 self,
        app: Option<&'life1 str>,
    ) -> Pin<Box<dyn Future<Output = CoreResult<Observation>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move {
            Ok(Observation {
                app: app.unwrap_or_default().to_string(),
                text: String::new(),
                frame_seq: Some(2),
            })
        })
    }
}

impl CommandSink for StaleExecutor {
    fn dispatch<'life0, 'life1, 'life2, 'async_trait>(
        &'life0 self,
        _plan: &'life1 ActionPlan,
        step: &'life2 Step,
    ) -> Pin<Box<dyn Future<Output = CoreResult<Receipt>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        'life2: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move {
            self.dispatched.lock().expect("lock").push(step.op.clone());
            Ok(Receipt::confirmed("turn-1", &step.step_id))
        })
    }

    fn reset<'life0, 'life1, 'async_trait>(
        &'life0 self,
        _app: Option<&'life1 str>,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move {})
    }
}

impl Executor for StaleExecutor {
    fn wait_until<'life0, 'life1, 'async_trait>(
        &'life0 self,
        _cond: &'life1 gd_core::Condition,
        _timeout_ms: u64,
    ) -> Pin<Box<dyn Future<Output = CoreResult<WaitOutcome>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move { Ok(WaitOutcome::Matched) })
    }

    fn quit<'life0, 'life1, 'async_trait>(
        &'life0 self,
        _app: &'life1 str,
        _timeout_ms: u64,
    ) -> Pin<Box<dyn Future<Output = CoreResult<()>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move { Ok(()) })
    }
}

#[tokio::test]
async fn multi_turn_tool_call_records_thread_receipts_events_and_usage() {
    let replies = vec![
        Ok(PlannerReply::text("")
            .with_tool_calls(vec![ToolCall::new("call_1", "click", r#"{"x":10,"y":20}"#)])
            .with_usage(Usage::new(5, 7))),
        Ok(PlannerReply::text("done \"finished\"").with_usage(Usage::new(2, 3))),
    ];
    let mut planner = FakePlanner::new(replies);
    let exec = FakeExecutor::new();
    let events = CollectAgentEvents::new();
    let opts = SessionOptions {
        events: Some(&events),
        ..SessionOptions::default()
    };
    let outcome = run_session_with(&mut planner, &exec, "click and finish", &bg_cfg(), &opts).await;
    assert_eq!(outcome.stop, StopReason::Done);
    assert_eq!(outcome.done.as_deref(), Some("finished"));
    assert_eq!(outcome.turns, 2);
    assert_eq!(outcome.usage, Usage::new(7, 10));
    assert_eq!(exec.dispatched_ops(), vec!["pointer.click", "control.done"]);
    assert_eq!(planner.seen().len(), 2);
    assert_eq!(planner.seen()[0].0, 0);
    assert_eq!(planner.seen()[1].0, 1);
    assert!(planner.seen()[1].2.contains("turn effect: Confirmed"));
    assert!(planner.seen()[1].2.contains("steps: 1"));

    let seen = events.events();
    assert!(seen.iter().any(|event| matches!(
        event,
        AgentEvent::Projection { kept, .. } if *kept >= 2
    )));
    assert!(seen.iter().any(|event| matches!(
        event,
        AgentEvent::Usage { usage, total, .. }
            if *usage == Usage::new(5, 7) && *total == Usage::new(5, 7)
    )));
    assert!(seen.iter().any(|event| matches!(
        event,
        AgentEvent::Usage { usage, total, .. }
            if *usage == Usage::new(2, 3) && *total == Usage::new(7, 10)
    )));
    assert!(seen
        .iter()
        .any(|event| matches!(event, AgentEvent::Receipt { .. })));
    assert!(seen.iter().any(|event| matches!(
        event,
        AgentEvent::Closing {
            may_finish_early: true,
            ..
        }
    )));
    assert!(seen.iter().any(|event| matches!(
        event,
        AgentEvent::Stopped {
            reason: StopReason::Done,
            ..
        }
    )));
}

#[tokio::test]
async fn multi_turn_thread_contains_user_assistant_tool_and_feedback() {
    let replies = vec![
        Ok(PlannerReply::text("").with_tool_calls(vec![ToolCall::new(
            "call_1",
            "click",
            r#"{"x":10,"y":20}"#,
        )])),
        Ok(PlannerReply::text("done \"finished\"")),
    ];
    let mut planner = FakePlanner::new(replies);
    let exec = FakeExecutor::new();
    let events = CollectAgentEvents::new();
    let opts = SessionOptions {
        events: Some(&events),
        ..SessionOptions::default()
    };
    let mut state = SessionState::new();
    let outcome = run_session_state(
        &mut planner,
        &exec,
        "click and finish",
        &bg_cfg(),
        &mut state,
        &opts,
    )
    .await;
    assert_eq!(outcome.stop, StopReason::Done);
    let messages = state.thread.messages();
    assert_eq!(messages[0].role, Role::User);
    assert_eq!(messages[0].content, "click and finish");
    assert_eq!(messages[1].role, Role::Assistant);
    assert_eq!(messages[1].tool_calls.len(), 1);
    assert_eq!(messages[2].role, Role::Tool);
    assert_eq!(messages[2].tool_call_id.as_deref(), Some("call_1"));
    assert_eq!(messages[2].name.as_deref(), Some("click"));
    assert!(messages[2].content.contains("confirmed"));
    assert_eq!(messages[3].role, Role::Assistant);
    assert_eq!(messages[3].content, "done \"finished\"");
    let thread_events: Vec<_> = events
        .events()
        .into_iter()
        .filter_map(|event| match event {
            AgentEvent::ThreadMessage { role, .. } => Some(role),
            _ => None,
        })
        .collect();
    assert_eq!(
        thread_events,
        vec![Role::User, Role::Assistant, Role::Tool, Role::Assistant]
    );
}

#[tokio::test]
async fn steering_is_fifo_preserves_instruction_and_empty_reply_gets_nudged() {
    let handle = SessionHandle::new();
    handle.push_steer("first steer");
    handle.push_steer("second steer");
    let mut state = SessionState::with_handle(handle);
    let mut planner = FakePlanner::from_text([Ok("done \"steered\"")]);
    let exec = FakeExecutor::new();
    let events = CollectAgentEvents::new();
    let opts = SessionOptions {
        events: Some(&events),
        ..SessionOptions::default()
    };
    let outcome = run_session_state(
        &mut planner,
        &exec,
        "primary goal",
        &bg_cfg(),
        &mut state,
        &opts,
    )
    .await;
    assert_eq!(outcome.stop, StopReason::Done);
    let (turn, instruction, feedback) = &planner.seen()[0];
    assert_eq!(*turn, 0);
    assert_eq!(instruction, "primary goal");
    let first = feedback.find("first steer").expect("first steer");
    let second = feedback.find("second steer").expect("second steer");
    assert!(first < second, "{feedback}");
    let steer_events: Vec<_> = events
        .events()
        .into_iter()
        .filter_map(|event| match event {
            AgentEvent::Steer { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(steer_events, vec!["first steer", "second steer"]);
    assert!(state
        .thread
        .messages()
        .iter()
        .any(|message| message.role == Role::User && message.content == "primary goal"));

    let mut planner = FakePlanner::new(vec![
        Ok(PlannerReply::text("")),
        Ok(PlannerReply::text("done \"nudged\"")),
    ]);
    let exec = FakeExecutor::new();
    let events = CollectAgentEvents::new();
    let opts = SessionOptions {
        events: Some(&events),
        ..SessionOptions::default()
    };
    let outcome = run_session_with(&mut planner, &exec, "empty goal", &bg_cfg(), &opts).await;
    assert_eq!(outcome.stop, StopReason::Done);
    assert_eq!(outcome.turns, 2);
    assert!(planner.seen()[1].2.contains("previous reply was empty"));
    assert!(events
        .events()
        .iter()
        .any(|event| matches!(event, AgentEvent::EmptyNudge { .. })));
}

#[tokio::test]
async fn abort_continue_resumes_same_thread_without_duplicate_user_message() {
    let handle = SessionHandle::new();
    handle.request_abort();
    let mut state = SessionState::with_handle(handle.clone());
    let mut planner = FakePlanner::from_text([Ok("done \"resumed\"")]);
    let exec = FakeExecutor::new();
    let opts = SessionOptions::default();
    let aborted = run_session_state(
        &mut planner,
        &exec,
        "resume goal",
        &bg_cfg(),
        &mut state,
        &opts,
    )
    .await;
    assert_eq!(aborted.stop, StopReason::Aborted);
    assert_eq!(aborted.turns, 0);
    assert!(exec.dispatched_ops().is_empty());
    assert!(planner.seen().is_empty());
    assert_eq!(state.thread.messages().len(), 1);

    assert_eq!(handle.request_continue(), gd_agent::LoopControl::Continue);
    assert!(!handle.is_aborted());
    let resumed = run_session_state(
        &mut planner,
        &exec,
        "resume goal",
        &bg_cfg(),
        &mut state,
        &opts,
    )
    .await;
    assert_eq!(resumed.stop, StopReason::Done);
    assert_eq!(resumed.done.as_deref(), Some("resumed"));
    assert_eq!(
        state
            .thread
            .messages()
            .iter()
            .filter(|message| message.role == Role::User)
            .count(),
        1
    );
    assert_eq!(exec.dispatched_ops(), vec!["control.done"]);
}

#[tokio::test]
async fn approval_approved_denied_missing_and_hard_deny() {
    // Approved high-risk action (press cmd+q requires confirmation).
    let mut planner = FakePlanner::from_text([Ok("press cmd+q\ndone \"quit\"")]);
    let exec = FakeExecutor::new();
    let approval = FixedApproval::new(ConfirmDecision::Approved);
    let events = CollectAgentEvents::new();
    let opts = SessionOptions {
        approval: Some(&approval),
        events: Some(&events),
        ..SessionOptions::default()
    };
    let outcome = run_session_with(&mut planner, &exec, "quit", &bg_cfg(), &opts).await;
    assert_eq!(outcome.stop, StopReason::Done);
    assert_eq!(approval.calls.load(Ordering::SeqCst), 1);
    assert_eq!(exec.dispatched_ops(), vec!["key.chord", "control.done"]);
    assert!(events
        .events()
        .iter()
        .any(|event| matches!(event, AgentEvent::ApprovalRequested { .. })));
    assert!(events.events().iter().any(|event| matches!(
        event,
        AgentEvent::ApprovalDecision {
            decision: ConfirmDecision::Approved,
            ..
        }
    )));

    // Denied approval stops before dispatch.
    let mut planner = FakePlanner::from_text([Ok("press cmd+q\ndone \"quit\"")]);
    let exec = FakeExecutor::new();
    let approval = FixedApproval::new(ConfirmDecision::Denied);
    let opts = SessionOptions {
        approval: Some(&approval),
        ..SessionOptions::default()
    };
    let outcome = run_session_with(&mut planner, &exec, "quit", &bg_cfg(), &opts).await;
    assert!(matches!(outcome.stop, StopReason::ApprovalDenied(_)));
    assert_eq!(outcome.effect, gd_core::ActionEffect::Refused);
    assert!(exec.dispatched_ops().is_empty());

    // Missing approval fails closed as confirmation_required.
    let mut planner = FakePlanner::from_text([Ok("press cmd+q")]);
    let exec = FakeExecutor::new();
    let outcome = run_session_with(
        &mut planner,
        &exec,
        "quit",
        &bg_cfg(),
        &SessionOptions::default(),
    )
    .await;
    assert!(matches!(outcome.stop, StopReason::ApprovalDenied(_)));
    assert!(exec.dispatched_ops().is_empty());

    // Hard deny stops even with an approving hook.
    let mut planner = FakePlanner::from_text([Ok("type \"rm -rf /\"")]);
    let exec = FakeExecutor::new();
    let approval = FixedApproval::new(ConfirmDecision::Approved);
    let opts = SessionOptions {
        approval: Some(&approval),
        ..SessionOptions::default()
    };
    let outcome = run_session_with(&mut planner, &exec, "danger", &bg_cfg(), &opts).await;
    assert!(matches!(outcome.stop, StopReason::SafetyDenied(_)));
    assert_eq!(outcome.effect, gd_core::ActionEffect::Refused);
    assert!(exec.dispatched_ops().is_empty());
    assert_eq!(approval.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn stale_capture_feedback_retries_with_refreshed_frame() {
    let mut planner =
        FakePlanner::from_text([Ok("click 10 20"), Ok("click 10 20\ndone \"fresh\"")]);
    let exec = StaleExecutor::new();
    let events = CollectAgentEvents::new();
    let opts = SessionOptions {
        events: Some(&events),
        ..SessionOptions::default()
    };
    let outcome = run_session_with(&mut planner, &exec, "click", &bg_cfg(), &opts).await;
    assert_eq!(outcome.stop, StopReason::Done);
    assert_eq!(outcome.turns, 2);
    assert_eq!(outcome.done.as_deref(), Some("fresh"));
    assert_eq!(exec.dispatched_ops(), vec!["pointer.click", "control.done"]);
    assert!(planner.seen()[1].2.contains("stale capture"));
    assert!(planner.seen()[1].2.contains("stale_context"));
    assert!(events.events().iter().any(|event| matches!(
        event,
        AgentEvent::Receipt { receipt, .. }
            if receipt.error_code.as_deref() == Some("stale_context")
    )));
}

#[tokio::test]
async fn malformed_tool_call_feedback_continues_and_then_succeeds() {
    let mut planner = FakePlanner::new(vec![
        Ok(PlannerReply::text("")
            .with_tool_calls(vec![ToolCall::new("call_bad", "click", r#"{"x":"#)])),
        Ok(PlannerReply::text("done \"ok\"")),
    ]);
    let exec = FakeExecutor::new();
    let events = CollectAgentEvents::new();
    let opts = SessionOptions {
        events: Some(&events),
        ..SessionOptions::default()
    };
    let mut state = SessionState::new();
    let outcome =
        run_session_state(&mut planner, &exec, "click", &bg_cfg(), &mut state, &opts).await;
    assert_eq!(outcome.stop, StopReason::Done);
    assert_eq!(outcome.turns, 2);
    assert_eq!(exec.dispatched_ops(), vec!["control.done"]);
    assert!(planner.seen()[1].2.contains("malformed tool calls"));
    assert!(events
        .events()
        .iter()
        .any(|event| matches!(event, AgentEvent::ToolCallMalformed { .. })));
    assert!(state
        .thread
        .messages()
        .iter()
        .any(|message| { message.role == Role::Tool && message.content.contains("malformed") }));
}

#[tokio::test]
async fn projection_budget_and_thread_merge_emit_events() {
    let mut state = SessionState::new().with_max_context_tokens(4);
    state.thread.push_system("rules");
    state.thread.push_user("old message that is long");
    let mut other = Thread::new();
    other.push_user("merged note");
    let events = CollectAgentEvents::new();
    let added = state.merge_thread(&other, Some(&events));
    assert_eq!(added, 1);
    assert!(events
        .events()
        .iter()
        .any(|event| matches!(event, AgentEvent::ThreadMerged { added: 1, .. })));

    let mut planner = FakePlanner::from_text([Ok("done \"ok\"")]);
    let exec = FakeExecutor::new();
    let opts = SessionOptions {
        events: Some(&events),
        ..SessionOptions::default()
    };
    let outcome =
        run_session_state(&mut planner, &exec, "goal", &bg_cfg(), &mut state, &opts).await;
    assert_eq!(outcome.stop, StopReason::Done);
    assert!(events.events().iter().any(|event| matches!(
        event,
        AgentEvent::Projection {
            dropped,
            budget_tokens: 4,
            ..
        } if *dropped > 0
    )));
}

#[tokio::test]
async fn model_planner_abort_mid_stream_and_continue_and_timeout() {
    let events = vec![
        sse_data(r#"{"choices":[{"delta":{"content":"say \"slow\"\n"}}]}"#),
        sse_data(r#"{"choices":[{"delta":{"content":"done \"late\""}}]}"#),
        sse_data("[DONE]"),
    ];
    let (base, server) = spawn_server(vec![MockReply::sse_delayed(events, 150)]);
    let client = ProviderClient::new(
        ProviderEndpoint::custom(ProviderKind::OpenAi, format!("{base}/v1"), "gpt-test"),
        EgressPolicy::for_local_tests(),
        SecretString::new("sk-abort-secret"),
        ProviderOptions::default(),
    )
    .unwrap();
    let mut planner = ModelPlanner::new(client, ModelPlannerConfig::default());
    let exec = FakeExecutor::new();
    let handle = SessionHandle::new();
    let mut state = SessionState::with_handle(handle.clone());
    let events = CollectAgentEvents::new();
    let opts = SessionOptions {
        events: Some(&events),
        ..SessionOptions::default()
    };
    let abort_handle = handle.clone();
    let cfg = bg_cfg();
    let (outcome, ()) = tokio::join!(
        run_session_state(&mut planner, &exec, "slow goal", &cfg, &mut state, &opts),
        async move {
            tokio::time::sleep(Duration::from_millis(30)).await;
            abort_handle.request_abort();
        }
    );
    assert_eq!(outcome.stop, StopReason::Aborted);
    assert!(exec.dispatched_ops().is_empty());
    assert!(handle.is_aborted());
    server.abort();
    let _ = server.await;

    // Continue resets the cancel token and resumes the same thread.
    assert_eq!(handle.request_continue(), gd_agent::LoopControl::Continue);
    let resumed_events = vec![
        sse_data(r#"{"choices":[{"delta":{"content":"done \"resumed\""}}]}"#),
        sse_data(r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#),
        sse_data("[DONE]"),
    ];
    let (base, server) = spawn_server(vec![MockReply::sse(resumed_events)]);
    let client = ProviderClient::new(
        ProviderEndpoint::custom(ProviderKind::OpenAi, format!("{base}/v1"), "gpt-test"),
        EgressPolicy::for_local_tests(),
        SecretString::new("sk-abort-secret"),
        ProviderOptions::default(),
    )
    .unwrap();
    let mut planner = ModelPlanner::new(client, ModelPlannerConfig::default());
    let resumed = run_session_state(
        &mut planner,
        &exec,
        "slow goal",
        &bg_cfg(),
        &mut state,
        &opts,
    )
    .await;
    assert_eq!(resumed.stop, StopReason::Done);
    assert_eq!(resumed.done.as_deref(), Some("resumed"));
    assert_eq!(
        state
            .thread
            .messages()
            .iter()
            .filter(|message| message.role == Role::User)
            .count(),
        1
    );
    let _ = server.await;

    // Timeout stops the turn and cancels the stream.
    let slow = vec![
        sse_data(r#"{"choices":[{"delta":{"content":"say \"never\"\n"}}]}"#),
        sse_data("[DONE]"),
    ];
    let (base, server) = spawn_server(vec![MockReply::sse_delayed(slow, 200)]);
    let client = ProviderClient::new(
        ProviderEndpoint::custom(ProviderKind::OpenAi, format!("{base}/v1"), "gpt-test"),
        EgressPolicy::for_local_tests(),
        SecretString::new("sk-timeout-secret"),
        ProviderOptions::default(),
    )
    .unwrap();
    let mut planner = ModelPlanner::new(client, ModelPlannerConfig::default());
    let exec = FakeExecutor::new();
    let timeout_events = CollectAgentEvents::new();
    let opts = SessionOptions {
        events: Some(&timeout_events),
        planner_timeout_ms: Some(20),
        ..SessionOptions::default()
    };
    let outcome = run_session_with(&mut planner, &exec, "timeout goal", &bg_cfg(), &opts).await;
    assert_eq!(outcome.stop, StopReason::PlannerTimeout);
    assert!(exec.dispatched_ops().is_empty());
    assert!(timeout_events
        .events()
        .iter()
        .any(|event| matches!(event, AgentEvent::Error { .. })));
    server.abort();
    let _ = server.await;
}

#[tokio::test]
async fn fake_provider_planner_works_behind_agent_planner_trait() {
    let exec = FakeExecutor::new();
    let mut planner =
        FakeProviderPlanner::new(FakeProvider::new(["say \"fp\"\n", "done \"fp done\""]));
    let events = CollectAgentEvents::new();
    let opts = SessionOptions {
        events: Some(&events),
        ..SessionOptions::default()
    };
    let outcome = run_session_with(&mut planner, &exec, "fp goal", &bg_cfg(), &opts).await;
    assert_eq!(outcome.stop, StopReason::Done);
    assert_eq!(outcome.said, vec!["fp".to_string()]);
    assert_eq!(outcome.done.as_deref(), Some("fp done"));
    assert_eq!(exec.dispatched_ops(), vec!["control.say", "control.done"]);
    assert!(events.events().iter().any(
        |event| matches!(event, AgentEvent::PlannerDelta { text, .. } if text == "say \"fp\"\n")
    ));

    let mut failing = FakeProviderPlanner::new(FakeProvider::failing("provider down"));
    let outcome = run_session_with(
        &mut failing,
        &exec,
        "fp goal",
        &bg_cfg(),
        &SessionOptions::default(),
    )
    .await;
    assert!(matches!(outcome.stop, StopReason::PlannerError(_)));
    assert!(format!("{:?}", outcome.stop).contains("provider down"));
}

#[test]
fn planner_error_variants_format_safely() {
    assert_eq!(
        PlannerError::Refused("policy".into()).to_string(),
        "planner refused: policy"
    );
    assert_eq!(PlannerError::Cancelled.to_string(), "planner cancelled");
}

#[tokio::test]
async fn max_tokens_stop_reason_feeds_back_truncation() {
    let mut planner = FakePlanner::new(vec![
        Ok(PlannerReply::text("").with_stop_reason(ModelStopReason::MaxTokens)),
        Ok(PlannerReply::text("done \"short\"")),
    ]);
    let exec = FakeExecutor::new();
    let events = CollectAgentEvents::new();
    let opts = SessionOptions {
        events: Some(&events),
        ..SessionOptions::default()
    };
    let outcome = run_session_with(&mut planner, &exec, "long goal", &bg_cfg(), &opts).await;
    assert_eq!(outcome.stop, StopReason::Done);
    assert_eq!(outcome.turns, 2);
    assert!(planner.seen()[1].2.contains("max_tokens"));
    assert!(events.events().iter().any(|event| matches!(
        event,
        AgentEvent::PlannerFinished {
            stop_reason: Some(ModelStopReason::MaxTokens),
            ..
        }
    )));
}
