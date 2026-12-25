use std::collections::VecDeque;

use gd_agent::{PlanRequest, Planner, SessionConfig, StopReason};
use gd_core::FakeExecutor;
use gd_live::{
    dispatch_voice_turn, RoutedVoiceTurn, TranscriptSource, VecEventSink, VoiceAgentEvent,
    VoiceAgentOutcome, VoiceTurn, VoiceTurnRouter,
};
use gd_protocol::Mode;

struct ScriptedPlanner {
    replies: VecDeque<Result<String, String>>,
    seen: Vec<String>,
}

impl ScriptedPlanner {
    fn new(replies: impl IntoIterator<Item = Result<&'static str, &'static str>>) -> Self {
        Self {
            replies: replies
                .into_iter()
                .map(|r| r.map(str::to_string).map_err(str::to_string))
                .collect(),
            seen: Vec::new(),
        }
    }
}

impl Planner for ScriptedPlanner {
    fn plan(&mut self, request: &PlanRequest<'_>) -> Result<String, String> {
        self.seen.push(request.instruction.to_string());
        self.replies
            .pop_front()
            .unwrap_or_else(|| Err("script exhausted".into()))
    }
}

fn background_config() -> SessionConfig {
    SessionConfig {
        mode: Mode::Background,
        width: Some(1280),
        height: Some(800),
        limits: Default::default(),
        timeout_ms: Some(1_000),
    }
}

fn turn(utterance_id: u64, text: &str, at_ms: u64) -> VoiceTurn {
    VoiceTurn::new(
        utterance_id,
        text,
        TranscriptSource::ProviderRealtime,
        at_ms,
    )
}

#[tokio::test]
async fn instant_shortcuts_bypass_planner_and_dedupe_within_window() {
    let mut router = VoiceTurnRouter::new();
    let mut planner = ScriptedPlanner::new([Ok("done \"should not run\"")]);
    let exec = FakeExecutor::new();
    let cfg = background_config();
    let mut sink = VecEventSink::new();

    let first = dispatch_voice_turn(
        &mut router,
        &mut planner,
        &exec,
        &cfg,
        &turn(1, "  Go back. ", 1_000),
        &mut sink,
    )
    .await;
    assert_eq!(
        first,
        VoiceAgentOutcome::Instant {
            command: "press cmd+[".into()
        }
    );
    assert!(planner.seen.is_empty());
    assert!(exec.dispatched_ops().is_empty());

    let duplicate = dispatch_voice_turn(
        &mut router,
        &mut planner,
        &exec,
        &cfg,
        &turn(2, "go back", 2_000),
        &mut sink,
    )
    .await;
    assert_eq!(
        duplicate,
        VoiceAgentOutcome::SuppressedInstant {
            command: "press cmd+[".into()
        }
    );
    assert!(planner.seen.is_empty());
    assert!(exec.dispatched_ops().is_empty());
    assert!(sink.events().iter().any(|e| matches!(
        e,
        VoiceAgentEvent::InstantCommand {
            utterance_id: 1,
            ..
        }
    )));
    assert!(sink.events().iter().any(|e| matches!(
        e,
        VoiceAgentEvent::InstantSuppressed {
            utterance_id: 2,
            ..
        }
    )));

    // After the 15 s dedup window the shortcut fires again.
    let later = dispatch_voice_turn(
        &mut router,
        &mut planner,
        &exec,
        &cfg,
        &turn(3, "go back", 17_000),
        &mut sink,
    )
    .await;
    assert!(matches!(later, VoiceAgentOutcome::Instant { .. }));
    assert!(planner.seen.is_empty());
}

#[tokio::test]
async fn planner_turn_runs_real_agent_session_and_executor() {
    let mut router = VoiceTurnRouter::new();
    let mut planner = ScriptedPlanner::new([Ok("say \"working\"\ndone \"finished\"")]);
    let exec = FakeExecutor::new();
    let cfg = background_config();
    let mut sink = VecEventSink::new();

    let outcome = dispatch_voice_turn(
        &mut router,
        &mut planner,
        &exec,
        &cfg,
        &turn(7, "  reload the settings page  ", 100),
        &mut sink,
    )
    .await;
    assert_eq!(planner.seen, vec!["reload the settings page"]);
    match outcome {
        VoiceAgentOutcome::Agent(session) => {
            assert_eq!(session.stop, StopReason::Done);
            assert_eq!(session.done.as_deref(), Some("finished"));
            assert_eq!(session.said, vec!["working".to_string()]);
            assert_eq!(session.turns, 1);
        }
        other => panic!("expected agent outcome, got {other:?}"),
    }
    assert_eq!(exec.dispatched_ops(), vec!["control.say", "control.done"]);
    assert!(sink.events().iter().any(|e| matches!(
        e,
        VoiceAgentEvent::PlannerStarted { utterance_id: 7, instruction } if instruction == "reload the settings page"
    )));
    assert!(sink.events().iter().any(|e| matches!(
        e,
        VoiceAgentEvent::AgentOutcome {
            utterance_id: 7,
            ..
        }
    )));
}

#[tokio::test]
async fn planner_and_executor_failures_do_not_fake_success() {
    // Planner failure.
    let mut router = VoiceTurnRouter::new();
    let mut planner = ScriptedPlanner::new([Err("planner offline")]);
    let exec = FakeExecutor::new();
    let cfg = background_config();
    let mut sink = VecEventSink::new();
    let outcome = dispatch_voice_turn(
        &mut router,
        &mut planner,
        &exec,
        &cfg,
        &turn(1, "open the browser", 0),
        &mut sink,
    )
    .await;
    match outcome {
        VoiceAgentOutcome::Agent(session) => {
            assert_eq!(
                session.stop,
                StopReason::PlannerError("planner offline".into())
            );
            assert_eq!(session.done, None);
            assert!(session.receipts.is_empty());
        }
        other => panic!("expected agent outcome, got {other:?}"),
    }
    assert!(exec.dispatched_ops().is_empty());

    // Executor failure on the first step.
    let mut planner = ScriptedPlanner::new([Ok("click 10 20\ndone \"x\"")]);
    let exec = FakeExecutor::new();
    exec.fail_next_dispatch("denied");
    let mut sink = VecEventSink::new();
    let outcome = dispatch_voice_turn(
        &mut router,
        &mut planner,
        &exec,
        &cfg,
        &turn(2, "click the button", 100),
        &mut sink,
    )
    .await;
    match outcome {
        VoiceAgentOutcome::Agent(session) => {
            assert!(
                matches!(session.stop, StopReason::ExecutorError(_)),
                "got {:?}",
                session.stop
            );
            assert_eq!(session.done, None);
            assert!(session.receipts.is_empty());
        }
        other => panic!("expected agent outcome, got {other:?}"),
    }
    assert!(exec.dispatched_ops().is_empty());
}

#[tokio::test]
async fn empty_and_oversized_transcripts_are_rejected_before_planning() {
    let mut router = VoiceTurnRouter::new().with_max_chars(5);
    let mut planner = ScriptedPlanner::new([Ok("done \"x\"")]);
    let exec = FakeExecutor::new();
    let cfg = background_config();
    let mut sink = VecEventSink::new();

    assert_eq!(router.route(&turn(1, "   ", 0)), RoutedVoiceTurn::Empty);
    let empty = dispatch_voice_turn(
        &mut router,
        &mut planner,
        &exec,
        &cfg,
        &turn(1, "   ", 0),
        &mut sink,
    )
    .await;
    assert_eq!(empty, VoiceAgentOutcome::Empty);

    let too_long = dispatch_voice_turn(
        &mut router,
        &mut planner,
        &exec,
        &cfg,
        &turn(2, "123456", 0),
        &mut sink,
    )
    .await;
    assert_eq!(too_long, VoiceAgentOutcome::TooLong { chars: 6, max: 5 });
    assert!(planner.seen.is_empty());
    assert!(exec.dispatched_ops().is_empty());
    assert_eq!(
        sink.events()
            .iter()
            .filter(|e| matches!(e, VoiceAgentEvent::Rejected { .. }))
            .count(),
        2
    );
}
