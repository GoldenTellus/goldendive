use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use gd_agent::{PlanRequest, Planner, SessionConfig, StopReason};
use gd_core::FakeExecutor;
use gd_live::{
    InterruptReason, RealtimeEvent, TranscriptSource, VecEventSink, VoiceAgentOutcome,
    VoiceBridgeEvent, VoiceRunner, VoiceRunnerConfig, VoiceRunnerEvent, VoiceRunnerState,
    VoiceTurnRouter,
};
use gd_protocol::Mode;
use gd_stt::{
    samples_to_bytes, AudioError, FakeStreamingAsr, FakeUtteranceScript, GateConfig, GatingMode,
    HelperJsonlCall, HelperReply, InputGate, PipelineConfig, PlatformError, SegmentConfig,
    SpeechEndKind, TtsError, VoicePipeline,
};
use serde_json::{json, Map, Value};

const RATE: u32 = 24_000;
const FRAME_SAMPLES: usize = 480;

fn b64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(b2 & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

enum ScriptResult {
    Ok(Value),
    HelperError(&'static str, &'static str),
    Transport(PlatformError),
}

fn ok(payload: Value) -> ScriptResult {
    ScriptResult::Ok(payload)
}

fn helper_error(code: &'static str, message: &'static str) -> ScriptResult {
    ScriptResult::HelperError(code, message)
}

fn transport_error(error: PlatformError) -> ScriptResult {
    ScriptResult::Transport(error)
}

struct FakeState {
    requests: Vec<(String, Value)>,
    queue: HashMap<String, VecDeque<ScriptResult>>,
    speech_n: u64,
    audio_end_n: u64,
    play_n: u64,
}

impl FakeState {
    fn new() -> Self {
        Self {
            requests: Vec::new(),
            queue: HashMap::new(),
            speech_n: 0,
            audio_end_n: 0,
            play_n: 0,
        }
    }

    fn script(&mut self, op: &str, result: ScriptResult) {
        self.queue
            .entry(op.to_string())
            .or_default()
            .push_back(result);
    }

    fn take_script(&mut self, op: &str) -> Option<ScriptResult> {
        self.queue.get_mut(op).and_then(VecDeque::pop_front)
    }

    fn requests_for(&self, op: &str) -> Vec<Value> {
        self.requests
            .iter()
            .filter(|(requested, _)| requested == op)
            .map(|(_, args)| args.clone())
            .collect()
    }
}

struct FakeCall {
    state: Arc<Mutex<FakeState>>,
    next_id: u64,
}

impl FakeCall {
    fn new() -> (Self, Arc<Mutex<FakeState>>) {
        let state = Arc::new(Mutex::new(FakeState::new()));
        (
            Self {
                state: Arc::clone(&state),
                next_id: 1,
            },
            state,
        )
    }
}

fn default_result(state: &mut FakeState, op: &str, args: &Map<String, Value>) -> ScriptResult {
    match op {
        "audio.capture.start" => {
            let rate = args
                .get("sample_rate")
                .and_then(Value::as_u64)
                .unwrap_or(u64::from(RATE));
            let frame_ms = args.get("frame_ms").and_then(Value::as_u64).unwrap_or(20);
            let max_queue = args
                .get("max_queue_frames")
                .and_then(Value::as_u64)
                .unwrap_or(64);
            let frame_samples = rate * frame_ms / 1000;
            ok(json!({
                "capture": true,
                "permission": "granted",
                "state": "running",
                "active": true,
                "sample_rate": rate,
                "frame_ms": frame_ms,
                "frame_samples": frame_samples,
                "max_queue_frames": max_queue,
                "queued_frames": 0
            }))
        }
        "audio.capture.read" => ok(json!({
            "frames": [],
            "frame_count": 0,
            "remaining_frames": 0,
            "remaining_bytes": 0,
            "active": true,
            "state": "running"
        })),
        "audio.capture.stop" => ok(json!({
            "stopped": true,
            "partial_samples_flushed": 0,
            "state": "idle",
            "active": false,
            "queued_frames": 0,
            "queued_samples": 0,
            "queued_bytes": 0
        })),
        "audio.capture.cancel" => ok(json!({
            "cancelled": true,
            "was_active": true,
            "discarded_frames": 0,
            "discarded_samples": 0,
            "discarded_bytes": 0,
            "partial_samples_discarded": 0,
            "state": "idle",
            "active": false
        })),
        "audio.status" => ok(json!({
            "permissions": {"microphone": "granted", "granted": true},
            "muted": false,
            "capture": {
                "state": "running",
                "active": true,
                "sample_rate": RATE,
                "frame_ms": 20,
                "frame_samples": FRAME_SAMPLES
            },
            "playback": {"state": "idle", "muted": false, "queued_frames": 0, "last_end": null},
            "speech": {"speaking": false, "last_event": null, "last_audio_end_id": null}
        })),
        "tts.speak" => {
            let speech = state.speech_n;
            let audio_end = state.audio_end_n;
            state.speech_n = state.speech_n.saturating_add(1);
            state.audio_end_n = state.audio_end_n.saturating_add(1);
            ok(json!({
                "speech_fallback": true,
                "utterance_id": format!("speech-{speech}"),
                "audio_end_id": format!("system-{audio_end}"),
                "speaking": true
            }))
        }
        "tts.stop" => {
            let speech = state.speech_n.saturating_sub(1);
            let audio_end = state.audio_end_n.saturating_sub(1);
            ok(json!({
                "stopped": true,
                "utterance_id": format!("speech-{speech}"),
                "audio_end_id": format!("system-{audio_end}"),
                "reason": args.get("reason").cloned().unwrap_or(json!("stop")),
                "boundary": args.get("boundary").cloned().unwrap_or(json!("immediate")),
                "speaking": false,
                "speech_fallback": true
            }))
        }
        "audio.play" => {
            let pcm = args.get("pcm").and_then(Value::as_str).unwrap_or_default();
            let bytes = pcm.trim_end_matches('=').len() * 6 / 8;
            let play = state.play_n;
            state.play_n = state.play_n.saturating_add(1);
            ok(json!({
                "queued": true,
                "play_id": format!("play-{play}"),
                "audio_end_id": format!("audioend-{play}"),
                "frames": 1,
                "samples": bytes / 2,
                "bytes": bytes,
                "sample_rate": args.get("sample_rate").cloned().unwrap_or(json!(RATE)),
                "frame_ms": args.get("frame_ms").cloned().unwrap_or(json!(20)),
                "duration_ms": 20,
                "state": "playing"
            }))
        }
        "audio.stop" => ok(json!({
            "stopped": true,
            "play_id": null,
            "audio_end_id": null,
            "flushed_frames": 0,
            "flushed_samples": 0,
            "reason": args.get("reason").cloned().unwrap_or(json!("stop")),
            "state": "idle",
            "speech_stopped": false,
            "speaking": false
        })),
        "audio.mute" => ok(json!({
            "muted": args.get("muted").cloned().unwrap_or(json!(false)),
            "changed": true,
            "playback_stopped": false,
            "play_id": null,
            "audio_end_id": null,
            "flushed_frames": 0,
            "flushed_samples": 0,
            "speech_stopped": false,
            "state": "idle",
            "speaking": false
        })),
        "audio.barge_in" => ok(json!({
            "barge_in": true,
            "stopped": false,
            "play_id": null,
            "audio_end_id": null,
            "flushed_frames": 0,
            "flushed_samples": 0,
            "state": "idle",
            "speech_stopped": false,
            "speech_utterance_id": null,
            "speech_audio_end_id": null,
            "speech_reason": null,
            "speaking": false
        })),
        _ => helper_error("unsupported", "unsupported: fake op"),
    }
}

impl HelperJsonlCall for FakeCall {
    fn call_helper(
        &mut self,
        op: &str,
        args: Map<String, Value>,
    ) -> Result<HelperReply, PlatformError> {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        let mut state = self.state.lock().unwrap();
        state
            .requests
            .push((op.to_string(), Value::Object(args.clone())));
        let result = match state.take_script(op) {
            Some(result) => result,
            None => default_result(&mut state, op, &args),
        };
        match result {
            ScriptResult::Ok(mut payload) => {
                let map = payload
                    .as_object_mut()
                    .ok_or_else(|| PlatformError::Protocol("fake payload not object".into()))?;
                map.insert("id".into(), json!(id));
                map.insert("ok".into(), json!(true));
                Ok(HelperReply {
                    id,
                    ok: true,
                    code: None,
                    error: None,
                    payload: map.clone(),
                })
            }
            ScriptResult::HelperError(code, message) => Ok(HelperReply {
                id,
                ok: false,
                code: Some(code.to_string()),
                error: Some(message.to_string()),
                payload: Map::new(),
            }),
            ScriptResult::Transport(error) => Err(error),
        }
    }
}

fn script(state: &Arc<Mutex<FakeState>>, op: &str, result: ScriptResult) {
    state.lock().unwrap().script(op, result);
}

fn frame_json(seq: u64, amplitude: i16) -> Value {
    let bytes = samples_to_bytes(&vec![amplitude; FRAME_SAMPLES]);
    json!({
        "seq": seq,
        "timestamp_ms": seq * 20,
        "sample_rate": RATE,
        "samples": FRAME_SAMPLES,
        "bytes": bytes.len(),
        "rms": 0.0,
        "pcm": b64_encode(&bytes)
    })
}

fn utterance_frames() -> Vec<Value> {
    (0..9)
        .map(|seq| {
            let amplitude = if (2..6).contains(&seq) { 10_000 } else { 0 };
            frame_json(seq, amplitude)
        })
        .collect()
}

fn read_reply(frames: Vec<Value>) -> Value {
    let frame_count = frames.len();
    json!({
        "frames": frames,
        "frame_count": frame_count,
        "remaining_frames": 0,
        "remaining_bytes": 0,
        "active": true,
        "state": "running",
        "last_error": null
    })
}

fn pipeline(asr: FakeStreamingAsr) -> VoicePipeline {
    let gate = InputGate::new(GatingMode::Continuous, false, GateConfig::default(), None).unwrap();
    let config = PipelineConfig {
        sample_rate_hz: RATE,
        segment: SegmentConfig {
            min_speech_ms: 40,
            ..SegmentConfig::default()
        },
        ..PipelineConfig::default()
    };
    VoicePipeline::new(config, Box::new(asr), gate)
}

struct ScriptedPlanner {
    replies: VecDeque<Result<String, String>>,
    seen: Vec<String>,
}

impl ScriptedPlanner {
    fn new(replies: impl IntoIterator<Item = Result<&'static str, &'static str>>) -> Self {
        Self {
            replies: replies
                .into_iter()
                .map(|reply| reply.map(str::to_string).map_err(str::to_string))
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

#[tokio::test]
async fn runner_full_flow_frames_vad_asr_agent_dispatch() {
    let (call, state) = FakeCall::new();
    script(
        &state,
        "audio.capture.read",
        ok(read_reply(utterance_frames())),
    );
    let asr = FakeStreamingAsr::with_scripts([
        FakeUtteranceScript::new("open settings").with_partials(["open", "open settings"])
    ]);
    let mut runner = VoiceRunner::new(VoiceRunnerConfig::default(), call, pipeline(asr)).unwrap();

    assert_eq!(runner.start(), vec![VoiceRunnerEvent::Started]);
    assert_eq!(runner.state(), VoiceRunnerState::Running);
    let events = runner.poll();
    assert!(events.iter().any(|event| matches!(
        event,
        VoiceRunnerEvent::Bridge(VoiceBridgeEvent::TranscriptPartial {
            source: TranscriptSource::LocalAsr,
            text,
            ..
        }) if text == "open"
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        VoiceRunnerEvent::Bridge(VoiceBridgeEvent::TranscriptFinal {
            source: TranscriptSource::LocalAsr,
            text,
            truncated: false,
            ..
        }) if text == "open settings"
    )));
    let agent_turn = events
        .iter()
        .find_map(|event| match event {
            VoiceRunnerEvent::Bridge(VoiceBridgeEvent::AgentTurn(turn)) => Some(turn.clone()),
            _ => None,
        })
        .expect("agent turn from local final");
    assert_eq!(agent_turn.text, "open settings");
    assert_eq!(agent_turn.source, TranscriptSource::LocalAsr);
    assert_eq!(runner.pending_turn_count(), 1);

    let mut router = VoiceTurnRouter::new();
    let mut planner = ScriptedPlanner::new([Ok("say \"opening\"\ndone \"opened\"")]);
    let executor = FakeExecutor::new();
    let mut sink = VecEventSink::new();
    let outcomes = runner
        .dispatch_pending_turns(
            &mut router,
            &mut planner,
            &executor,
            &background_config(),
            &mut sink,
        )
        .await;
    assert_eq!(outcomes.len(), 1);
    match &outcomes[0] {
        VoiceAgentOutcome::Agent(session) => {
            assert_eq!(session.stop, StopReason::Done);
            assert_eq!(session.done.as_deref(), Some("opened"));
            assert_eq!(session.said, vec!["opening".to_string()]);
        }
        other => panic!("expected agent outcome, got {other:?}"),
    }
    assert_eq!(planner.seen, vec!["open settings"]);
    assert_eq!(
        executor.dispatched_ops(),
        vec!["control.say", "control.done"]
    );
    assert_eq!(runner.pending_turn_count(), 0);

    let requests = state.lock().unwrap().requests.clone();
    assert_eq!(requests[0].0, "audio.capture.start");
    assert_eq!(requests[0].1["sample_rate"], RATE);
    assert_eq!(requests[0].1["frame_ms"], 20);
    assert_eq!(requests[0].1["max_queue_frames"], 64);
    assert_eq!(requests[1].0, "audio.capture.read");
    assert_eq!(requests[1].1["max_frames"], 32);
    assert_eq!(requests[1].1["max_bytes"], 65_536);

    assert!(runner.stop().contains(&VoiceRunnerEvent::Stopped));
    assert_eq!(runner.state(), VoiceRunnerState::Stopped);
}

#[test]
fn runner_permission_denied_and_auth_failure_are_structured() {
    let (call, state) = FakeCall::new();
    script(
        &state,
        "audio.capture.start",
        helper_error(
            "permission",
            "permission: microphone permission is not granted",
        ),
    );
    let mut runner = VoiceRunner::new(
        VoiceRunnerConfig::default(),
        call,
        pipeline(FakeStreamingAsr::new()),
    )
    .unwrap();
    let events = runner.start();
    assert!(events.iter().any(|event| matches!(
        event,
        VoiceRunnerEvent::PermissionDenied {
            error: AudioError::PermissionDenied
        }
    )));
    assert_eq!(runner.state(), VoiceRunnerState::PermissionDenied);
    assert!(runner.poll().is_empty());

    // A later reconnect retries capture.start (permission may have been granted).
    let reconnected = runner.reconnect();
    assert!(reconnected.contains(&VoiceRunnerEvent::Reconnected { attempt: 1 }));
    assert_eq!(runner.state(), VoiceRunnerState::Running);
    assert!(runner.helper_available());

    let (call, state) = FakeCall::new();
    script(
        &state,
        "audio.capture.start",
        helper_error("auth_failed", "auth_failed: missing or invalid auth token"),
    );
    let mut runner = VoiceRunner::new(
        VoiceRunnerConfig::default(),
        call,
        pipeline(FakeStreamingAsr::new()),
    )
    .unwrap();
    let events = runner.start();
    assert!(events.iter().any(|event| matches!(
        event,
        VoiceRunnerEvent::AudioError {
            stage: "helper",
            error: AudioError::AuthFailed
        }
    )));
    assert_eq!(runner.state(), VoiceRunnerState::Failed);
    script(
        &state,
        "tts.speak",
        helper_error("auth_failed", "auth_failed: missing or invalid auth token"),
    );
    let speak_events = runner.speak("hello");
    assert!(speak_events.iter().any(|event| matches!(
        event,
        VoiceRunnerEvent::TtsError {
            error: TtsError::AuthFailed
        }
    )));
    assert_eq!(runner.tts_fallback_count(), 0);
}

#[test]
fn runner_helper_unavailable_falls_back_to_fake_tts_and_reconnects() {
    let (call, state) = FakeCall::new();
    script(
        &state,
        "audio.capture.start",
        transport_error(PlatformError::Io(
            "connect helper socket: connection refused".into(),
        )),
    );
    let mut runner = VoiceRunner::new(
        VoiceRunnerConfig::default(),
        call,
        pipeline(FakeStreamingAsr::new()),
    )
    .unwrap();
    let events = runner.start();
    assert!(events.iter().any(|event| matches!(
        event,
        VoiceRunnerEvent::Fallback {
            reason: AudioError::Unavailable(_)
        }
    )));
    assert_eq!(runner.state(), VoiceRunnerState::Degraded);
    assert!(!runner.helper_available());

    let speak_events = runner.speak("hello fallback");
    assert!(speak_events.iter().any(|event| matches!(
        event,
        VoiceRunnerEvent::Bridge(VoiceBridgeEvent::AudioOut {
            speech_fallback: false,
            samples,
            ..
        }) if !samples.is_empty()
    )));
    assert!(!speak_events
        .iter()
        .any(|event| matches!(event, VoiceRunnerEvent::TtsError { .. })));
    assert_eq!(runner.tts_fallback_count(), 1);
    assert!(state.lock().unwrap().requests_for("tts.speak").is_empty());

    // Helper returns: reconnect restarts capture and helper TTS is used again.
    let reconnected = runner.reconnect();
    assert!(reconnected.contains(&VoiceRunnerEvent::Reconnected { attempt: 1 }));
    assert_eq!(runner.state(), VoiceRunnerState::Running);
    assert!(runner.helper_available());
    let speak_events = runner.speak("hello helper");
    assert!(speak_events.iter().any(|event| matches!(
        event,
        VoiceRunnerEvent::Bridge(VoiceBridgeEvent::AudioOut {
            speech_fallback: true,
            ..
        })
    )));
    let tts_speak = state.lock().unwrap().requests_for("tts.speak");
    assert_eq!(tts_speak.len(), 1);
    assert_eq!(tts_speak[0]["text"], "hello helper");

    // Mid-session helper failure falls back transparently with a structured event.
    let (call, state) = FakeCall::new();
    script(
        &state,
        "tts.speak",
        transport_error(PlatformError::Io("socket closed".into())),
    );
    let mut runner = VoiceRunner::new(
        VoiceRunnerConfig::default(),
        call,
        pipeline(FakeStreamingAsr::new()),
    )
    .unwrap();
    assert_eq!(runner.start(), vec![VoiceRunnerEvent::Started]);
    let events = runner.speak("mid-session fallback");
    assert!(events.iter().any(|event| matches!(
        event,
        VoiceRunnerEvent::TtsFallback {
            reason: TtsError::Unavailable(_)
        }
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        VoiceRunnerEvent::Bridge(VoiceBridgeEvent::AudioOut {
            speech_fallback: false,
            samples,
            ..
        }) if !samples.is_empty()
    )));
    assert_eq!(runner.state(), VoiceRunnerState::Degraded);
    assert_eq!(runner.tts_fallback_count(), 1);
}

#[test]
fn runner_tts_poll_end_barge_in_mute_stop_and_cancel() {
    let (call, state) = FakeCall::new();
    let mut runner = VoiceRunner::new(
        VoiceRunnerConfig::default(),
        call,
        pipeline(FakeStreamingAsr::new()),
    )
    .unwrap();
    assert_eq!(runner.start(), vec![VoiceRunnerEvent::Started]);

    let speak_events = runner.speak("hello");
    let audio_end_id = speak_events
        .iter()
        .find_map(|event| match event {
            VoiceRunnerEvent::Bridge(VoiceBridgeEvent::AudioOut {
                audio_end_id: Some(id),
                speech_fallback: true,
                ..
            }) => Some(id.clone()),
            _ => None,
        })
        .expect("helper speech audio_end_id");
    assert_eq!(audio_end_id, "system-0");
    assert!(
        speak_events.contains(&VoiceRunnerEvent::Bridge(VoiceBridgeEvent::AudioEnded {
            audio_end_id: "system-0".into()
        }))
    );

    script(
        &state,
        "audio.status",
        ok(json!({
            "speech": {
                "speaking": true,
                "last_event": "started",
                "last_audio_end_id": null
            }
        })),
    );
    script(
        &state,
        "audio.status",
        ok(json!({
            "speech": {
                "speaking": false,
                "last_event": "finished",
                "last_event_utterance_id": "speech-0",
                "last_audio_end_id": "system-0"
            }
        })),
    );
    assert!(runner.poll_audio_end().is_empty());
    let ended = runner.wait_for_audio_end();
    assert!(ended.contains(&VoiceRunnerEvent::TtsAudioEnded {
        utterance_id: Some("speech-0".into()),
        audio_end_id: "system-0".into(),
        kind: SpeechEndKind::Finished,
    }));
    assert!(runner.poll_audio_end().is_empty());

    // Barge-in stops helper speech (tts.stop) and playback (audio.barge_in).
    runner.speak("interrupt me");
    let barge = runner.barge_in(InterruptReason::BargeIn);
    assert!(barge.contains(&VoiceRunnerEvent::Bridge(
        VoiceBridgeEvent::BargeInCancelled {
            reason: InterruptReason::BargeIn
        }
    )));
    assert!(barge.contains(&VoiceRunnerEvent::BargeIn {
        reason: InterruptReason::BargeIn
    }));
    assert!(runner.poll_audio_end().is_empty());
    let requests = state.lock().unwrap().requests.clone();
    let stop_request = requests
        .iter()
        .rev()
        .find(|(op, _)| op == "tts.stop")
        .cloned()
        .expect("tts.stop on barge-in");
    assert_eq!(stop_request.1["reason"], "interrupt");
    assert_eq!(stop_request.1["boundary"], "immediate");
    assert!(requests.iter().any(|(op, _)| op == "audio.barge_in"));

    // Mute/unmute maps to audio.mute and suppresses local audio.
    let muted = runner.set_muted(true);
    assert!(muted.contains(&VoiceRunnerEvent::Muted { muted: true }));
    assert!(muted.contains(&VoiceRunnerEvent::Bridge(
        VoiceBridgeEvent::ProviderCommand(gd_live::RealtimeCommand::SetMuted(true))
    )));
    assert!(runner.is_muted());
    assert!(runner.poll().is_empty());
    let latest_mute = state
        .lock()
        .unwrap()
        .requests_for("audio.mute")
        .pop()
        .expect("audio.mute");
    assert_eq!(latest_mute["muted"], true);
    let unmuted = runner.set_muted(false);
    assert!(unmuted.contains(&VoiceRunnerEvent::Muted { muted: false }));
    assert!(!runner.is_muted());
    let latest_mute = state
        .lock()
        .unwrap()
        .requests_for("audio.mute")
        .pop()
        .expect("audio.mute unmute");
    assert_eq!(latest_mute["muted"], false);

    // Stop flushes capture and stops active helper speech via tts.stop reason=stop.
    runner.speak("stop me");
    let stopped = runner.stop();
    assert!(stopped.contains(&VoiceRunnerEvent::Stopped));
    assert_eq!(runner.state(), VoiceRunnerState::Stopped);
    let requests = state.lock().unwrap().requests.clone();
    assert!(requests.iter().any(|(op, _)| op == "audio.capture.stop"));
    let final_stop = requests
        .iter()
        .rev()
        .find(|(op, _)| op == "tts.stop")
        .cloned()
        .expect("tts.stop on stop");
    assert_eq!(final_stop.1["reason"], "stop");

    // Restart and cancel: audio.capture.cancel + audio.barge_in, local pipeline dropped.
    assert_eq!(runner.start(), vec![VoiceRunnerEvent::Started]);
    runner.speak("cancel me");
    let cancelled = runner.cancel();
    assert!(cancelled.contains(&VoiceRunnerEvent::Stopped));
    assert_eq!(runner.state(), VoiceRunnerState::Stopped);
    let requests = state.lock().unwrap().requests.clone();
    assert!(requests.iter().any(|(op, _)| op == "audio.capture.cancel"));
    assert!(requests.iter().any(|(op, _)| op == "audio.barge_in"));
}

#[test]
fn runner_provider_audio_plays_and_reconnect_events_forward_without_replay() {
    let (call, state) = FakeCall::new();
    let mut runner = VoiceRunner::new(
        VoiceRunnerConfig::default(),
        call,
        pipeline(FakeStreamingAsr::new()),
    )
    .unwrap();
    assert_eq!(runner.start(), vec![VoiceRunnerEvent::Started]);

    let play_reply = json!({
        "queued": true,
        "play_id": "play-7",
        "audio_end_id": "audioend-7",
        "frames": 1,
        "samples": 480,
        "bytes": 960,
        "sample_rate": RATE,
        "frame_ms": 20,
        "duration_ms": 20,
        "state": "playing"
    });
    script(&state, "audio.play", ok(play_reply.clone()));
    script(&state, "audio.play", ok(play_reply.clone()));
    let delta_bytes = samples_to_bytes(&vec![7i16; FRAME_SAMPLES * 2]);
    let events = runner.on_provider_event(RealtimeEvent::AudioDelta {
        bytes: delta_bytes,
        response_id: Some("r1".into()),
        item_id: Some("item-1".into()),
    });
    let audio_out_count = events
        .iter()
        .filter(|event| {
            matches!(
                event,
                VoiceRunnerEvent::Bridge(VoiceBridgeEvent::AudioOut { .. })
            )
        })
        .count();
    assert_eq!(audio_out_count, 2);
    let done = runner.on_provider_event(RealtimeEvent::AudioDone {
        response_id: Some("r1".into()),
        item_id: Some("item-1".into()),
    });
    assert!(
        done.contains(&VoiceRunnerEvent::Bridge(VoiceBridgeEvent::AudioEnded {
            audio_end_id: "item-1".into()
        }))
    );
    let play_requests = state.lock().unwrap().requests_for("audio.play");
    assert_eq!(play_requests.len(), 2);
    let expected_pcm = b64_encode(&samples_to_bytes(&vec![7i16; FRAME_SAMPLES]));
    for request in &play_requests {
        assert_eq!(request["pcm"], expected_pcm);
        assert_eq!(request["sample_rate"], RATE);
        assert_eq!(request["frame_ms"], 20);
    }

    script(
        &state,
        "audio.status",
        ok(json!({
            "playback": {
                "state": "idle",
                "muted": false,
                "queued_frames": 0,
                "last_end": {
                    "play_id": "play-7",
                    "audio_end_id": "audioend-7",
                    "reason": "completed",
                    "cancelled": false,
                    "frames": 2,
                    "samples": 960,
                    "sample_rate": RATE
                }
            }
        })),
    );
    let ended = runner.poll_playback_end();
    assert!(ended.iter().any(|event| matches!(
        event,
        VoiceRunnerEvent::PlaybackEnded { end }
            if end.play_id == "play-7"
                && end.audio_end_id == "audioend-7"
                && !end.cancelled
                && end.reason == "completed"
    )));
    assert!(runner.poll_playback_end().is_empty());

    // Provider reconnect events surface flags and do not replay queued audio.
    let reconnect = runner.on_provider_event(RealtimeEvent::Reconnecting {
        attempt: 2,
        delay_ms: 2_000,
        revalidate: true,
        replay: false,
    });
    assert!(reconnect.contains(&VoiceRunnerEvent::Bridge(
        VoiceBridgeEvent::ReconnectRequired {
            attempt: 2,
            delay_ms: 2_000,
            revalidate: true,
            replay: false
        }
    )));
    assert!(reconnect.iter().all(|event| !matches!(
        event,
        VoiceRunnerEvent::Bridge(VoiceBridgeEvent::AudioOut { .. })
    )));
    let reconnected = runner.on_provider_event(RealtimeEvent::Reconnected { attempt: 2 });
    assert!(
        reconnected.contains(&VoiceRunnerEvent::Bridge(VoiceBridgeEvent::Reconnected {
            attempt: 2
        }))
    );

    // Server-side SpeechStarted while provider audio is playing triggers helper barge-in.
    script(&state, "audio.play", ok(play_reply));
    let _ = runner.on_provider_event(RealtimeEvent::AudioDelta {
        bytes: samples_to_bytes(&vec![9i16; FRAME_SAMPLES]),
        response_id: Some("r2".into()),
        item_id: Some("item-2".into()),
    });
    let barge = runner.on_provider_event(RealtimeEvent::SpeechStarted);
    assert!(barge.contains(&VoiceRunnerEvent::Bridge(
        VoiceBridgeEvent::BargeInCancelled {
            reason: InterruptReason::BargeIn
        }
    )));
    assert!(state
        .lock()
        .unwrap()
        .requests
        .iter()
        .any(|(op, _)| op == "audio.barge_in"));
}
