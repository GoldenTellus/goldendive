#![allow(clippy::type_complexity)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use gd_live::{TranscriptSource, VoiceBridgeEvent, VoiceRunnerEvent, VoiceRunnerState, VoiceTurn};
use gd_stt::{AudioError, TtsError, MAX_TTS_CHARS};
use goldendive_desktop_lib::probe::HelperHealth;
use goldendive_desktop_lib::voice::service::{EngineFactory, HelperProbe, SecretSource};
use goldendive_desktop_lib::voice::types::{
    MAX_EVENTS_PER_CALL, MAX_PENDING_TURNS, MAX_TURN_CHARS,
};
use goldendive_desktop_lib::voice::{VoiceEngine, VoiceError, VoiceService, VoiceStartRequest};

#[derive(Default)]
struct FakeState {
    calls: Vec<String>,
    state: Option<VoiceRunnerState>,
    muted: bool,
    helper_available: bool,
    start_events: Vec<VoiceRunnerEvent>,
    poll_events: VecDeque<Vec<VoiceRunnerEvent>>,
    stop_events: Vec<VoiceRunnerEvent>,
    cancel_events: Vec<VoiceRunnerEvent>,
    ptt_events: VecDeque<Vec<VoiceRunnerEvent>>,
    speak_events: Vec<VoiceRunnerEvent>,
    turns: VecDeque<Vec<VoiceTurn>>,
    speak_texts: Vec<String>,
    ptt_values: Vec<bool>,
}

#[derive(Clone)]
struct FakeEngine {
    inner: Arc<Mutex<FakeState>>,
}

impl FakeEngine {
    fn new() -> (Self, Arc<Mutex<FakeState>>) {
        let inner = Arc::new(Mutex::new(FakeState {
            state: Some(VoiceRunnerState::Idle),
            helper_available: true,
            ..Default::default()
        }));
        (
            Self {
                inner: inner.clone(),
            },
            inner,
        )
    }
}

impl VoiceEngine for FakeEngine {
    fn start(&mut self) -> Vec<VoiceRunnerEvent> {
        let mut state = self.inner.lock().expect("fake lock");
        state.calls.push("start".into());
        let events = state.start_events.clone();
        state.state = Some(
            if events
                .iter()
                .any(|event| matches!(event, VoiceRunnerEvent::PermissionDenied { .. }))
            {
                VoiceRunnerState::PermissionDenied
            } else {
                VoiceRunnerState::Running
            },
        );
        events
    }

    fn poll(&mut self) -> Vec<VoiceRunnerEvent> {
        let mut state = self.inner.lock().expect("fake lock");
        state.calls.push("poll".into());
        state.poll_events.pop_front().unwrap_or_default()
    }

    fn stop(&mut self) -> Vec<VoiceRunnerEvent> {
        let mut state = self.inner.lock().expect("fake lock");
        state.calls.push("stop".into());
        state.state = Some(VoiceRunnerState::Stopped);
        state.stop_events.clone()
    }

    fn cancel(&mut self) -> Vec<VoiceRunnerEvent> {
        let mut state = self.inner.lock().expect("fake lock");
        state.calls.push("cancel".into());
        state.state = Some(VoiceRunnerState::Stopped);
        state.cancel_events.clone()
    }

    fn set_ptt(&mut self, pressed: bool) -> Vec<VoiceRunnerEvent> {
        let mut state = self.inner.lock().expect("fake lock");
        state.calls.push(format!("ptt:{pressed}"));
        state.ptt_values.push(pressed);
        state.ptt_events.pop_front().unwrap_or_default()
    }

    fn speak(&mut self, text: &str) -> Vec<VoiceRunnerEvent> {
        let mut state = self.inner.lock().expect("fake lock");
        state.calls.push("speak".into());
        state.speak_texts.push(text.to_string());
        state.speak_events.clone()
    }

    fn state(&self) -> VoiceRunnerState {
        self.inner
            .lock()
            .expect("fake lock")
            .state
            .unwrap_or(VoiceRunnerState::Idle)
    }

    fn is_muted(&self) -> bool {
        self.inner.lock().expect("fake lock").muted
    }

    fn helper_available(&self) -> bool {
        self.inner.lock().expect("fake lock").helper_available
    }

    fn take_pending_turns(&mut self) -> Vec<VoiceTurn> {
        let mut state = self.inner.lock().expect("fake lock");
        state.calls.push("turns".into());
        state.turns.pop_front().unwrap_or_default()
    }
}

fn probe(available: bool, code: &str) -> HelperProbe {
    let code = code.to_string();
    Arc::new(move || HelperHealth {
        state: if available { "ok" } else { "unavailable" }.into(),
        available,
        code: code.clone(),
        simulated: false,
        live_probe: true,
        detail: "test probe".into(),
        socket_path: "/tmp/test.sock".into(),
        ..Default::default()
    })
}

fn secrets(values: &[&str]) -> SecretSource {
    let values: Vec<String> = values.iter().map(|value| value.to_string()).collect();
    Arc::new(move || values.clone())
}

fn factory_from(engines: Vec<FakeEngine>) -> EngineFactory {
    let queue = Arc::new(Mutex::new(VecDeque::from(engines)));
    Arc::new(move |_request| {
        queue
            .lock()
            .expect("factory lock")
            .pop_front()
            .map(|engine| Box::new(engine) as Box<dyn VoiceEngine>)
            .ok_or_else(|| VoiceError::unavailable("helper_unavailable", "no scripted engine"))
    })
}

fn service_with(engines: Vec<FakeEngine>, secret_values: &[&str]) -> VoiceService {
    VoiceService::with_secret_source(
        factory_from(engines),
        probe(true, "ok"),
        secrets(secret_values),
    )
}

#[test]
fn lifecycle_maps_events_and_never_leaks_secrets_or_pcm() {
    const SECRET: &str = "sk-voice-super-secret-123";
    let (engine, state) = FakeEngine::new();
    {
        let mut st = state.lock().expect("state lock");
        st.start_events = vec![VoiceRunnerEvent::Started];
        st.poll_events.push_back(vec![
            VoiceRunnerEvent::Bridge(VoiceBridgeEvent::SpeechStarted {
                utterance_id: 1,
                started_at_ms: 0,
            }),
            VoiceRunnerEvent::Bridge(VoiceBridgeEvent::TranscriptPartial {
                utterance_id: Some(1),
                text: "hel".into(),
                source: TranscriptSource::LocalAsr,
            }),
            VoiceRunnerEvent::Bridge(VoiceBridgeEvent::TranscriptFinal {
                utterance_id: Some(1),
                text: "hello world".into(),
                audio_ms: 120,
                truncated: false,
                source: TranscriptSource::LocalAsr,
            }),
            VoiceRunnerEvent::Bridge(VoiceBridgeEvent::AgentTurn(VoiceTurn::new(
                1,
                "hello world",
                TranscriptSource::LocalAsr,
                120,
            ))),
            VoiceRunnerEvent::Bridge(VoiceBridgeEvent::AudioOut {
                audio_end_id: Some("sys-1".into()),
                samples: vec![32767, -32768, 12345],
                sample_rate_hz: 24_000,
                speech_fallback: true,
                final_chunk: true,
            }),
            VoiceRunnerEvent::Bridge(VoiceBridgeEvent::AudioEnded {
                audio_end_id: "sys-1".into(),
            }),
            VoiceRunnerEvent::TtsError {
                error: TtsError::Backend(format!("provider {SECRET} failed: Bearer tok-abc123")),
            },
        ]);
        st.stop_events = vec![VoiceRunnerEvent::Stopped];
        st.cancel_events = vec![VoiceRunnerEvent::Stopped];
        st.speak_events = vec![VoiceRunnerEvent::Bridge(VoiceBridgeEvent::AudioOut {
            audio_end_id: Some("sys-2".into()),
            samples: vec![4242, -4242],
            sample_rate_hz: 24_000,
            speech_fallback: true,
            final_chunk: true,
        })];
        st.ptt_events.push_back(Vec::new());
        st.ptt_events.push_back(vec![VoiceRunnerEvent::Bridge(
            VoiceBridgeEvent::TranscriptFinal {
                utterance_id: Some(2),
                text: "ptt done".into(),
                audio_ms: 40,
                truncated: false,
                source: TranscriptSource::LocalAsr,
            },
        )]);
        st.turns.push_back(vec![VoiceTurn::new(
            1,
            "hello world",
            TranscriptSource::LocalAsr,
            120,
        )]);
    }

    let service = service_with(vec![engine], &[SECRET]);
    let initial = service.status();
    assert_eq!(initial.state, "idle");
    assert!(!initial.engine_ready);
    assert!(!initial.active);
    assert!(initial.helper_available);
    assert_eq!(initial.helper_code.as_deref(), Some("ok"));
    assert_eq!(initial.pending_turns, 0);
    assert!(service.poll().events.is_empty());

    let request = VoiceStartRequest {
        mode: Some("continuous".into()),
        language: Some("en".into()),
        tts_voice: Some("Samantha".into()),
    };
    let started = service.start(request.clone()).expect("start");
    assert_eq!(started.status.state, "running");
    assert!(started.status.active);
    assert!(started.status.engine_ready);
    assert_eq!(started.status.mode.as_deref(), Some("continuous"));
    assert_eq!(started.events.len(), 1);
    assert_eq!(started.events[0].kind, "started");
    assert_eq!(started.events[0].state, "running");

    // Starting again while running is an idempotent no-op (no new factory call).
    let again = service.start(request).expect("idempotent start");
    assert!(again.events.is_empty());
    assert_eq!(again.status.state, "running");

    let polled = service.poll();
    let kinds: Vec<&str> = polled.events.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(
        kinds,
        vec![
            "speech_started",
            "transcript_partial",
            "transcript_final",
            "agent_turn",
            "audio_out",
            "audio_ended",
            "tts_error"
        ]
    );
    let partial = &polled.events[1];
    assert_eq!(partial.utterance_id, Some(1));
    assert_eq!(partial.text.as_deref(), Some("hel"));
    assert_eq!(partial.source.as_deref(), Some("local_asr"));
    let final_event = &polled.events[2];
    assert_eq!(final_event.utterance_id, Some(1));
    assert_eq!(final_event.text.as_deref(), Some("hello world"));
    assert_eq!(final_event.audio_ms, Some(120));
    assert_eq!(final_event.truncated, Some(false));
    assert_eq!(final_event.source.as_deref(), Some("local_asr"));
    let audio_out = &polled.events[4];
    assert_eq!(audio_out.audio_end_id.as_deref(), Some("sys-1"));
    assert_eq!(audio_out.sample_rate_hz, Some(24_000));
    assert_eq!(audio_out.speech_fallback, Some(true));
    assert_eq!(audio_out.final_chunk, Some(true));
    let tts_error = &polled.events[6];
    assert_eq!(tts_error.error_code.as_deref(), Some("tts_backend"));
    let message = tts_error.error_message.clone().expect("error message");
    assert!(message.contains("[REDACTED]"), "{message}");
    assert!(!message.contains(SECRET), "{message}");
    assert!(!message.contains("tok-abc123"), "{message}");

    let json = serde_json::to_string(&polled).expect("serialize outcome");
    assert!(json.contains("hello world"));
    assert!(!json.contains(SECRET));
    assert!(!json.contains("tok-abc123"));
    assert!(!json.contains("32767"));
    assert!(!json.contains("12345"));
    assert!(!json.contains("samples"));

    let turns = service.take_turns();
    assert_eq!(turns.len(), 1);
    assert_eq!(turns[0].utterance_id, 1);
    assert_eq!(turns[0].text, "hello world");
    assert_eq!(turns[0].source, "local_asr");
    assert!(service.take_turns().is_empty());

    // No new polled script -> empty events.
    assert!(service.poll().events.is_empty());

    let ptt_press = service.set_ptt(true);
    assert!(ptt_press.events.is_empty());
    let ptt_release = service.set_ptt(false);
    assert_eq!(ptt_release.events.len(), 1);
    assert_eq!(ptt_release.events[0].kind, "transcript_final");
    assert_eq!(ptt_release.events[0].text.as_deref(), Some("ptt done"));
    {
        let mut st = state.lock().expect("state lock");
        assert_eq!(st.ptt_values, vec![true, false]);
        st.muted = true;
    }

    let spoken = service.speak("hello tts").expect("speak");
    assert_eq!(spoken.events.len(), 1);
    assert_eq!(spoken.events[0].kind, "audio_out");
    assert_eq!(spoken.events[0].audio_end_id.as_deref(), Some("sys-2"));
    assert!(spoken.status.muted);
    let speak_json = serde_json::to_string(&spoken).expect("serialize speak");
    assert!(!speak_json.contains("4242"));
    assert!(!speak_json.contains("samples"));
    assert_eq!(
        state.lock().expect("state lock").speak_texts,
        vec!["hello tts"]
    );

    let stopped = service.stop();
    assert_eq!(stopped.events.len(), 1);
    assert_eq!(stopped.events[0].kind, "stopped");
    assert_eq!(stopped.status.state, "stopped");
    assert!(!stopped.status.active);
    let stop_again = service.stop();
    assert!(stop_again.events.is_empty());
    assert_eq!(stop_again.status.state, "stopped");
    assert!(service.cancel().events.is_empty());

    let calls = state.lock().expect("state lock").calls.clone();
    assert_eq!(calls.iter().filter(|call| *call == "stop").count(), 1);
    assert!(calls.contains(&"start".to_string()));
    assert!(calls.contains(&"poll".to_string()));
    assert!(calls.contains(&"speak".to_string()));
}

#[test]
fn cancel_is_idempotent_and_idle_operations_are_harmless() {
    let (engine, state) = FakeEngine::new();
    {
        let mut st = state.lock().expect("state lock");
        st.start_events = vec![VoiceRunnerEvent::Started];
        st.cancel_events = vec![VoiceRunnerEvent::Stopped];
    }
    let service = service_with(vec![engine], &[]);
    assert_eq!(
        service
            .start(VoiceStartRequest::default())
            .unwrap()
            .status
            .state,
        "running"
    );

    let cancelled = service.cancel();
    assert_eq!(cancelled.events.len(), 1);
    assert_eq!(cancelled.events[0].kind, "stopped");
    assert_eq!(cancelled.status.state, "stopped");
    assert!(service.cancel().events.is_empty());
    assert_eq!(
        state
            .lock()
            .expect("state lock")
            .calls
            .iter()
            .filter(|c| *c == "cancel")
            .count(),
        1
    );

    let idle = VoiceService::with_secret_source(
        factory_from(Vec::new()),
        probe(false, "unavailable"),
        secrets(&[]),
    );
    let status = idle.status();
    assert_eq!(status.state, "idle");
    assert!(!status.helper_available);
    assert_eq!(status.helper_code.as_deref(), Some("unavailable"));
    assert!(idle.poll().events.is_empty());
    assert!(idle.stop().events.is_empty());
    assert!(idle.cancel().events.is_empty());
    assert!(idle.set_ptt(true).events.is_empty());
    assert!(idle.take_turns().is_empty());

    let error = idle.speak("hello").expect_err("speak idle");
    assert_eq!(
        (error.status, error.code.as_str()),
        (409, "voice_not_started")
    );

    let empty = idle.speak("   ").expect_err("empty text");
    assert_eq!((empty.status, empty.code.as_str()), (400, "invalid_args"));
    let too_long = "a".repeat(MAX_TTS_CHARS + 1);
    let long = idle.speak(&too_long).expect_err("too long");
    assert_eq!((long.status, long.code.as_str()), (400, "invalid_args"));
    let control = idle.speak("bad\u{0007}text").expect_err("control");
    assert_eq!(
        (control.status, control.code.as_str()),
        (400, "invalid_args")
    );
}

#[test]
fn invalid_start_requests_are_400_without_creating_an_engine() {
    let (engine, state) = FakeEngine::new();
    let service = service_with(vec![engine], &[]);
    for request in [
        VoiceStartRequest {
            mode: Some("wake".into()),
            ..Default::default()
        },
        VoiceStartRequest {
            mode: Some("bogus".into()),
            ..Default::default()
        },
        VoiceStartRequest {
            language: Some("en\nUS".into()),
            ..Default::default()
        },
        VoiceStartRequest {
            language: Some("x".repeat(64)),
            ..Default::default()
        },
        VoiceStartRequest {
            tts_voice: Some("v".repeat(256)),
            ..Default::default()
        },
    ] {
        let error = service.start(request).expect_err("invalid start");
        assert_eq!((error.status, error.code.as_str()), (400, "invalid_args"));
    }
    assert!(state.lock().expect("state lock").calls.is_empty());
    assert_eq!(service.status().state, "idle");
}

#[test]
fn permission_denied_and_factory_errors_are_structured_and_redacted() {
    const SECRET: &str = "helper-token-super-secret-987";
    let (engine, state) = FakeEngine::new();
    state.lock().expect("state lock").start_events = vec![VoiceRunnerEvent::PermissionDenied {
        error: AudioError::PermissionDenied,
    }];
    let service = service_with(vec![engine], &[SECRET]);
    let outcome = service
        .start(VoiceStartRequest::default())
        .expect("start outcome");
    assert_eq!(outcome.events.len(), 1);
    assert_eq!(outcome.events[0].kind, "permission_denied");
    assert_eq!(
        outcome.events[0].error_code.as_deref(),
        Some("permission_denied")
    );
    assert_eq!(outcome.events[0].state, "permission_denied");
    assert_eq!(outcome.status.state, "permission_denied");
    assert!(!outcome.status.active);
    assert!(service.poll().events.is_empty());

    let factory: EngineFactory = Arc::new(move |_| {
        Err(VoiceError::unavailable(
            "helper_unavailable",
            format!("helper rejected token {SECRET}: Bearer abc123"),
        ))
    });
    let failing =
        VoiceService::with_secret_source(factory, probe(false, "unavailable"), secrets(&[SECRET]));
    let error = failing
        .start(VoiceStartRequest::default())
        .expect_err("factory error");
    assert_eq!(
        (error.status, error.code.as_str()),
        (503, "helper_unavailable")
    );
    assert!(!error.message.contains(SECRET), "{}", error.message);
    assert!(!error.message.contains("abc123"), "{}", error.message);
    assert!(error.message.contains("[REDACTED]"), "{}", error.message);
    let json = serde_json::to_string(&error).expect("serialize error");
    assert!(!json.contains(SECRET));
    assert_eq!(failing.status().state, "idle");
    assert!(!failing.status().engine_ready);
}

#[test]
fn events_and_pending_turns_are_bounded() {
    let (engine, state) = FakeEngine::new();
    {
        let mut st = state.lock().expect("state lock");
        st.start_events = vec![VoiceRunnerEvent::Started];
        let mut events = vec![VoiceRunnerEvent::Muted { muted: true }; 300];
        events.push(VoiceRunnerEvent::Stopped);
        st.poll_events.push_back(events);
        st.turns.push_back(
            (1..=40)
                .map(|id| {
                    let text = if id == 40 {
                        "x".repeat(MAX_TURN_CHARS + 50)
                    } else {
                        format!("turn-{id}")
                    };
                    VoiceTurn::new(id, text, TranscriptSource::LocalAsr, id)
                })
                .collect(),
        );
    }
    let service = service_with(vec![engine], &[]);
    let started = service.start(VoiceStartRequest::default()).expect("start");
    let turns = service.take_turns();
    assert_eq!(turns.len(), MAX_PENDING_TURNS);
    assert_eq!(turns.last().unwrap().utterance_id, 40);
    assert_eq!(turns.last().unwrap().text.chars().count(), MAX_TURN_CHARS);
    assert!(service.take_turns().is_empty());

    let polled = service.poll();
    assert_eq!(polled.events.len(), MAX_EVENTS_PER_CALL);
    assert_eq!(polled.events.first().unwrap().kind, "muted");
    assert_eq!(polled.events.last().unwrap().kind, "stopped");
    assert_eq!(started.status.pending_turns, MAX_PENDING_TURNS);
    assert_eq!(polled.status.pending_turns, 0);
}
