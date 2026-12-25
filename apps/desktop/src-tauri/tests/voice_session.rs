mod common;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use common::{executor_service, helper_service, FakeHelper};
use gd_live::{TranscriptSource, VoiceRunnerEvent, VoiceRunnerState, VoiceTurn};
use goldendive_desktop_lib::probe::HelperHealth;
use goldendive_desktop_lib::session::TaskState;
use goldendive_desktop_lib::voice::dispatch::{dispatch_turns, VoiceDispatchRequest};
use goldendive_desktop_lib::voice::service::{EngineFactory, HelperProbe};
use goldendive_desktop_lib::voice::types::{MAX_DISPATCH_TURNS, MAX_PENDING_TURNS, MAX_TURN_CHARS};
use goldendive_desktop_lib::voice::{VoiceEngine, VoiceService, VoiceStartRequest};

#[derive(Default)]
struct FakeState {
    state: Option<VoiceRunnerState>,
    turns: VecDeque<Vec<VoiceTurn>>,
}

#[derive(Clone)]
struct FakeEngine {
    inner: Arc<Mutex<FakeState>>,
}

impl FakeEngine {
    fn new(turns: Vec<VoiceTurn>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(FakeState {
                state: Some(VoiceRunnerState::Idle),
                turns: VecDeque::from([turns]),
            })),
        }
    }
}

impl VoiceEngine for FakeEngine {
    fn start(&mut self) -> Vec<VoiceRunnerEvent> {
        self.inner.lock().expect("lock").state = Some(VoiceRunnerState::Running);
        vec![VoiceRunnerEvent::Started]
    }

    fn poll(&mut self) -> Vec<VoiceRunnerEvent> {
        Vec::new()
    }

    fn stop(&mut self) -> Vec<VoiceRunnerEvent> {
        self.inner.lock().expect("lock").state = Some(VoiceRunnerState::Stopped);
        vec![VoiceRunnerEvent::Stopped]
    }

    fn cancel(&mut self) -> Vec<VoiceRunnerEvent> {
        self.stop()
    }

    fn set_ptt(&mut self, _pressed: bool) -> Vec<VoiceRunnerEvent> {
        Vec::new()
    }

    fn speak(&mut self, _text: &str) -> Vec<VoiceRunnerEvent> {
        Vec::new()
    }

    fn state(&self) -> VoiceRunnerState {
        self.inner
            .lock()
            .expect("lock")
            .state
            .unwrap_or(VoiceRunnerState::Idle)
    }

    fn is_muted(&self) -> bool {
        false
    }

    fn helper_available(&self) -> bool {
        true
    }

    fn take_pending_turns(&mut self) -> Vec<VoiceTurn> {
        self.inner
            .lock()
            .expect("lock")
            .turns
            .pop_front()
            .unwrap_or_default()
    }
}

fn turn(id: u64, text: &str) -> VoiceTurn {
    VoiceTurn::new(id, text, TranscriptSource::LocalAsr, id)
}

fn voice_with_turns(turns: Vec<VoiceTurn>) -> VoiceService {
    let engine = FakeEngine::new(turns);
    let factory: EngineFactory = Arc::new(move |_| Ok(Box::new(engine.clone())));
    let probe: HelperProbe = Arc::new(|| HelperHealth {
        state: "ok".into(),
        available: true,
        code: "ok".into(),
        detail: "test probe".into(),
        ..Default::default()
    });
    let service = VoiceService::new(factory, probe);
    service
        .start(VoiceStartRequest::default())
        .expect("voice start");
    service
}

#[test]
fn collected_turns_are_bounded_redacted_and_dispatchable_by_id() {
    const SECRET: &str = "sk-live-abcdef123456";
    let mut turns: Vec<VoiceTurn> = (1..40).map(|id| turn(id, &format!("turn-{id}"))).collect();
    turns.push(turn(40, &format!("type \"{SECRET}\"")));
    let voice = voice_with_turns(turns);

    let collected = voice.take_turns();
    assert_eq!(collected.len(), MAX_PENDING_TURNS);
    assert_eq!(collected.last().expect("last").utterance_id, 40);
    let last = collected.last().expect("last");
    assert!(last.text.contains("[REDACTED]"), "{}", last.text);
    assert!(!last.text.contains(SECRET));
    assert!(!serde_json::to_string(&collected)
        .expect("json")
        .contains(SECRET));
    assert!(voice.take_turns().is_empty());

    let (executor, session) = executor_service();
    let result = dispatch_turns(
        &voice,
        &session,
        VoiceDispatchRequest {
            turn_ids: Some(vec![40]),
            ..Default::default()
        },
    )
    .expect("dispatch collected turn");
    assert_eq!(result.mode, "dry-run");
    assert_eq!(result.turns.len(), 1);
    assert_eq!(result.turns[0].utterance_id, 40);
    let task = result.turns[0].task.as_ref().expect("task");
    assert_eq!(task.status, TaskState::Done);
    assert_eq!(task.mode, "dry-run");
    assert!(task.summary.contains("dry-run"));
    assert!(task.summary.contains("type_text"));
    assert!(task.error.is_none());
    assert!(executor.dispatched_ops().is_empty());

    let json = serde_json::to_string(&result).expect("json");
    assert!(!json.contains(SECRET));
    assert!(!json.contains("turn-40"));

    let repeat = dispatch_turns(
        &voice,
        &session,
        VoiceDispatchRequest {
            turn_ids: Some(vec![40]),
            ..Default::default()
        },
    )
    .expect_err("consumed turn");
    assert_eq!(
        (repeat.status, repeat.code.as_str()),
        (404, "turn_not_found")
    );
}

#[test]
fn dry_run_dispatches_bounded_batches_and_reports_no_pending_turns() {
    let turns = (1..=6).map(|id| turn(id, "click 10 20")).collect();
    let voice = voice_with_turns(turns);
    let (executor, session) = executor_service();

    let first = dispatch_turns(&voice, &session, VoiceDispatchRequest::default()).expect("batch");
    assert_eq!(first.mode, "dry-run");
    assert_eq!(first.turns.len(), MAX_DISPATCH_TURNS);
    for entry in &first.turns {
        assert!(entry.error.is_none());
        let task = entry.task.as_ref().expect("task");
        assert_eq!(task.status, TaskState::Done);
        assert_eq!(task.mode, "dry-run");
        assert!(task.summary.contains("dry-run"));
        assert!(task.summary.contains("click"));
    }
    assert!(executor.dispatched_ops().is_empty());
    assert_eq!(voice.status().pending_turns, 2);
    assert!(!serde_json::to_string(&first)
        .expect("json")
        .contains("click 10 20"));

    let second = dispatch_turns(&voice, &session, VoiceDispatchRequest::default()).expect("rest");
    assert_eq!(second.turns.len(), 2);
    let empty = dispatch_turns(&voice, &session, VoiceDispatchRequest::default())
        .expect_err("no pending turns");
    assert_eq!(
        (empty.status, empty.code.as_str()),
        (409, "no_pending_turns")
    );
}

#[test]
fn background_confirm_and_run_in_progress_are_surfaced_and_retryable() {
    let voice = voice_with_turns(vec![
        turn(1, "type \"send password\""),
        turn(2, "click 10 20"),
    ]);
    let helper = FakeHelper::start("voice-bridge");
    let session = helper_service(&helper, None);

    let first = dispatch_turns(
        &voice,
        &session,
        VoiceDispatchRequest {
            mode: Some("background".into()),
            turn_ids: Some(vec![1]),
            ..Default::default()
        },
    )
    .expect("first dispatch");
    let task = first.turns[0].task.as_ref().expect("pending task");
    assert_eq!(task.status, TaskState::Running);
    assert!(task.pending.is_some());
    assert_eq!(helper.ops(), vec!["health"]);

    let second = dispatch_turns(
        &voice,
        &session,
        VoiceDispatchRequest {
            mode: Some("background".into()),
            turn_ids: Some(vec![2]),
            ..Default::default()
        },
    )
    .expect("second result");
    assert!(second.turns[0].task.is_none());
    let error = second.turns[0].error.as_ref().expect("run_in_progress");
    assert_eq!(
        (error.status, error.code.as_str()),
        (409, "run_in_progress")
    );
    assert!(error.message.contains("in progress"), "{}", error.message);
    assert!(!serde_json::to_string(&second)
        .expect("json")
        .contains("click 10 20"));

    session.stop_task(None).expect("stop pending task");
    let retry = dispatch_turns(
        &voice,
        &session,
        VoiceDispatchRequest {
            mode: Some("background".into()),
            turn_ids: Some(vec![2]),
            ..Default::default()
        },
    )
    .expect("retry after stop");
    assert_eq!(
        retry.turns[0].task.as_ref().expect("task").status,
        TaskState::Done
    );
    assert_eq!(helper.ops().iter().filter(|op| *op == "click").count(), 1);
}

#[test]
fn drive_and_invalid_requests_reject_before_draining_turns() {
    let voice = voice_with_turns(vec![turn(1, "click 10 20")]);
    let (executor, session) = executor_service();

    let drive = dispatch_turns(
        &voice,
        &session,
        VoiceDispatchRequest {
            mode: Some("drive".into()),
            ..Default::default()
        },
    )
    .expect_err("drive rejected");
    assert_eq!(
        (drive.status, drive.code.as_str()),
        (400, "drive_not_supported")
    );
    assert_eq!(voice.status().pending_turns, 1);

    let guide = dispatch_turns(
        &voice,
        &session,
        VoiceDispatchRequest {
            mode: Some("guide".into()),
            ..Default::default()
        },
    )
    .expect_err("guide rejected");
    assert_eq!((guide.status, guide.code.as_str()), (400, "invalid_args"));

    for request in [
        VoiceDispatchRequest {
            apps: Some(Vec::new()),
            ..Default::default()
        },
        VoiceDispatchRequest {
            apps: Some(vec!["Safari\nEvil".into()]),
            ..Default::default()
        },
        VoiceDispatchRequest {
            turn_ids: Some(Vec::new()),
            ..Default::default()
        },
        VoiceDispatchRequest {
            turn_ids: Some(vec![1, 1]),
            ..Default::default()
        },
    ] {
        let error = dispatch_turns(&voice, &session, request).expect_err("invalid request");
        assert_eq!((error.status, error.code.as_str()), (400, "invalid_args"));
    }
    assert_eq!(voice.status().pending_turns, 1);

    let ok = dispatch_turns(
        &voice,
        &session,
        VoiceDispatchRequest {
            mode: Some("dry-run".into()),
            apps: Some(vec![" Safari ".into()]),
            turn_ids: Some(vec![1]),
        },
    )
    .expect("valid dispatch");
    assert_eq!(
        ok.turns[0].task.as_ref().expect("task").apps,
        vec!["Safari"]
    );
    assert!(executor.dispatched_ops().is_empty());
}

#[test]
fn empty_overlong_and_missing_turns_are_rejected_without_tasks() {
    let (_, session) = executor_service();
    let empty_voice = voice_with_turns(vec![turn(1, "   ")]);
    let error = dispatch_turns(&empty_voice, &session, VoiceDispatchRequest::default())
        .expect_err("empty turn");
    assert_eq!((error.status, error.code.as_str()), (400, "invalid_args"));
    assert_eq!(empty_voice.status().pending_turns, 1);
    assert_eq!(session.task_history().expect("history").count, 0);

    let overlong = "a".repeat(MAX_TURN_CHARS + 1);
    let long_voice = voice_with_turns(vec![turn(1, &overlong)]);
    let error = dispatch_turns(&long_voice, &session, VoiceDispatchRequest::default())
        .expect_err("overlong turn");
    assert_eq!((error.status, error.code.as_str()), (400, "invalid_args"));
    assert_eq!(long_voice.status().pending_turns, 1);

    let idle_voice = voice_with_turns(Vec::new());
    let error = dispatch_turns(&idle_voice, &session, VoiceDispatchRequest::default())
        .expect_err("no turns");
    assert_eq!(
        (error.status, error.code.as_str()),
        (409, "no_pending_turns")
    );
    assert!(!error.message.contains("click"));
    assert_eq!(session.task_history().expect("history").count, 0);
}

#[test]
fn prose_without_model_planner_returns_503_without_leaking_transcript() {
    const TRANSCRIPT: &str = "please tell me a secret sk-live-abcdef123456";
    let voice = voice_with_turns(vec![turn(1, TRANSCRIPT)]);
    let (_, session) = executor_service();

    let result = dispatch_turns(&voice, &session, VoiceDispatchRequest::default())
        .expect("per-turn planner error");
    assert_eq!(result.turns.len(), 1);
    assert!(result.turns[0].task.is_none());
    let error = result.turns[0].error.as_ref().expect("planner error");
    assert_eq!(
        (error.status, error.code.as_str()),
        (503, "planner_unavailable")
    );
    let json = serde_json::to_string(&result).expect("json");
    assert!(!json.contains("please tell"), "{json}");
    assert!(!json.contains("sk-live-abcdef123456"), "{json}");
    assert_eq!(session.task_history().expect("history").count, 0);
}
