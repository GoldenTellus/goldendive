use gd_stt::{
    AudioCapture, AudioFrame, BatchSttAsr, CaptureError, FakeSpeechBridge, FakeStreamingAsr,
    FakeTts, FakeUtteranceScript, GateConfig, GateError, GatingMode, InputGate, ModelError,
    ModelKind, ModelPermission, ModelRegistry, ModelState, PipelineConfig, PipelineEvent,
    PipelineStage, ScriptedWakeDetector, SegmentConfig, StreamingAsr, Stt, SystemTts,
    TranscriptEvent, TtsEngine, TtsRequest, VecCapture, VoicePipeline,
};

const RATE: u32 = 24_000;
const FRAME_SAMPLES: usize = 480;

fn frame(seq: u64, amplitude: i16) -> AudioFrame {
    AudioFrame::new(seq, seq * 20, RATE, vec![amplitude; FRAME_SAMPLES]).unwrap()
}

fn continuous_gate() -> InputGate {
    InputGate::new(GatingMode::Continuous, false, GateConfig::default(), None).unwrap()
}

struct LenStt;

impl Stt for LenStt {
    fn transcribe(&self, samples: &[i16], sample_rate_hz: u32) -> Result<String, String> {
        if sample_rate_hz != RATE {
            return Err("unexpected rate".into());
        }
        Ok(format!("len:{}", samples.len()))
    }
}

#[test]
fn capture_to_pipeline_partials_final_and_pre_roll() {
    let asr = FakeStreamingAsr::with_scripts([
        FakeUtteranceScript::new("reload the page").with_partials(["reload", "reload the"])
    ]);
    let mut pipeline =
        VoicePipeline::new(PipelineConfig::default(), Box::new(asr), continuous_gate());
    // 2 quiet frames (pre-roll), 4 loud frames, 3 quiet frames (hangover).
    let mut samples = vec![0i16; 2 * FRAME_SAMPLES];
    samples.extend(vec![10_000i16; 4 * FRAME_SAMPLES]);
    samples.extend(vec![0i16; 3 * FRAME_SAMPLES]);
    let mut capture = VecCapture::from_samples(&samples, RATE, 20).unwrap();
    let mut events = Vec::new();
    while let Some(frame) = capture.next_frame().unwrap() {
        events.extend(pipeline.push_frame(frame));
    }
    assert!(matches!(
        events.first(),
        Some(PipelineEvent::SpeechStarted {
            utterance_id: 1,
            started_at_ms: 0
        })
    ));
    let partials: Vec<&str> = events
        .iter()
        .filter_map(|e| match e {
            PipelineEvent::TranscriptPartial { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(partials, vec!["reload", "reload the"]);
    let final_event = events
        .iter()
        .find_map(|e| match e {
            PipelineEvent::TranscriptFinal {
                utterance_id,
                text,
                audio_ms,
                truncated,
            } => Some((*utterance_id, text.as_str(), *audio_ms, *truncated)),
            _ => None,
        })
        .expect("final transcript");
    assert_eq!(final_event.0, 1);
    assert_eq!(final_event.1, "reload the page");
    // Includes 2 pre-roll + 7 utterance frames = 9 * 20 ms.
    assert_eq!(final_event.2, 180);
    assert!(!final_event.3);
    assert!(events.iter().any(|e| matches!(
        e,
        PipelineEvent::SpeechEnded {
            utterance_id: 1,
            truncated: false,
            ..
        }
    )));
}

#[test]
fn ptt_gating_flushes_on_release_and_is_retired_in_realtime() {
    let asr = FakeStreamingAsr::with_scripts([FakeUtteranceScript::new("open settings")]);
    let gate = InputGate::new(GatingMode::PushToTalk, false, GateConfig::default(), None).unwrap();
    let mut pipeline = VoicePipeline::new(PipelineConfig::default(), Box::new(asr), gate);
    assert!(pipeline.set_ptt(true).is_empty());
    assert!(!pipeline.push_frame(frame(0, 10_000)).is_empty());
    for seq in 1..5 {
        let _ = pipeline.push_frame(frame(seq, 10_000));
    }
    assert!(pipeline.is_speaking());
    let release = pipeline.set_ptt(false);
    let final_text = release.iter().find_map(|e| match e {
        PipelineEvent::TranscriptFinal { text, .. } => Some(text.clone()),
        _ => None,
    });
    assert_eq!(final_text.as_deref(), Some("open settings"));
    assert!(!pipeline.is_speaking());

    // Frames while PTT is up are suppressed.
    assert!(pipeline.push_frame(frame(5, 10_000)).is_empty());

    // Enabling realtime retires PTT and restores continuous gating.
    assert_eq!(
        pipeline.set_realtime(true),
        Err(GateError::PttRetiredInRealtime)
    );
    assert!(pipeline.ptt_retired());
    assert_eq!(pipeline.gate_mode(), GatingMode::Continuous);
    let events = pipeline.push_frame(frame(6, 10_000));
    assert!(events
        .iter()
        .any(|e| matches!(e, PipelineEvent::SpeechStarted { .. })));
    pipeline.cancel();
}

#[test]
fn wake_gate_batch_asr_and_error_paths() {
    let gate = InputGate::new(
        GatingMode::Wake,
        false,
        GateConfig {
            wake_pre_roll_ms: 60,
            wake_window_ms: 100,
        },
        Some(Box::new(ScriptedWakeDetector::new(Some(3)))),
    )
    .unwrap();
    let asr = BatchSttAsr::new(LenStt);
    let cfg = PipelineConfig {
        segment: SegmentConfig {
            min_speech_ms: 40,
            ..SegmentConfig::default()
        },
        ..PipelineConfig::default()
    };
    let mut pipeline = VoicePipeline::new(cfg, Box::new(asr), gate);
    let mut events = Vec::new();
    for seq in 0..3 {
        assert!(pipeline.push_frame(frame(seq, 0)).is_empty());
    }
    // Trigger at seq 3; window 100 ms keeps through seq 7 (ends at 160 ms).
    for seq in 3..9 {
        events.extend(pipeline.push_frame(frame(seq, 10_000)));
    }
    let final_event = events
        .iter()
        .find_map(|e| match e {
            PipelineEvent::TranscriptFinal {
                text,
                truncated,
                audio_ms,
                ..
            } => Some((text.clone(), *truncated, *audio_ms)),
            _ => None,
        })
        .expect("wake utterance final");
    // Pre-roll 60 ms (3 frames) + 5 chunks (100 ms) = 160 ms = 3840 samples.
    assert_eq!(final_event.0, "len:3840");
    assert!(!final_event.1);
    assert_eq!(final_event.2, 160);

    // ASR failure surfaces as a PipelineEvent::Error, not a fake success.
    let asr = FakeStreamingAsr::with_scripts([FakeUtteranceScript::failing("x", "model failed")]);
    let mut pipeline =
        VoicePipeline::new(PipelineConfig::default(), Box::new(asr), continuous_gate());
    let mut events = Vec::new();
    for seq in 0..9 {
        let amplitude = if (2..5).contains(&seq) { 10_000 } else { 0 };
        events.extend(pipeline.push_frame(frame(seq, amplitude)));
    }
    assert!(events.iter().any(|e| matches!(
        e,
        PipelineEvent::Error {
            stage: PipelineStage::Asr,
            message
        } if message.contains("model failed")
    )));
    assert!(!events
        .iter()
        .any(|e| matches!(e, PipelineEvent::TranscriptFinal { .. })));

    // Sample-rate mismatch and malformed capture frames are rejected.
    let asr = FakeStreamingAsr::new();
    let mut pipeline =
        VoicePipeline::new(PipelineConfig::default(), Box::new(asr), continuous_gate());
    let bad = AudioFrame::new(0, 0, 16_000, vec![0; 320]).unwrap();
    assert!(matches!(
        pipeline.push_frame(bad).as_slice(),
        [PipelineEvent::Error {
            stage: PipelineStage::Vad,
            ..
        }]
    ));
    assert!(matches!(
        AudioFrame::from_pcm16(&[1, 2, 3], 0, 0, RATE),
        Err(CaptureError::OddPcmLength(3))
    ));
}

#[test]
fn fake_streaming_asr_represents_partial_final_and_cancel() {
    let mut asr = FakeStreamingAsr::with_scripts([
        FakeUtteranceScript::new("hello").with_partials(["hel"]),
        FakeUtteranceScript::new("dropped"),
    ]);
    let meta = gd_stt::AsrUtterance {
        id: 4,
        started_at_ms: 0,
        sample_rate_hz: RATE,
    };
    asr.start_utterance(&meta).unwrap();
    let partials = asr.feed(&[0; 480]).unwrap();
    assert_eq!(
        partials,
        vec![TranscriptEvent::Partial {
            utterance_id: 4,
            text: "hel".into()
        }]
    );
    let final_events = asr.finish(false).unwrap();
    assert!(matches!(
        final_events.last(),
        Some(TranscriptEvent::Final { text, .. }) if text == "hello"
    ));
    asr.start_utterance(&gd_stt::AsrUtterance { id: 5, ..meta })
        .unwrap();
    asr.cancel();
    assert_eq!(asr.canceled_ids(), &[5]);
}

#[test]
fn tts_fake_and_system_bridge_are_deterministic() {
    let mut tts = FakeTts::new();
    let out = tts
        .synthesize(&TtsRequest::new("next tab").with_voice("alloy"))
        .unwrap();
    assert_eq!(out.samples.len(), 8 * FRAME_SAMPLES);
    assert_eq!(out.chunks(20).len(), 8);
    assert_eq!(tts.requests().len(), 1);
    assert!(!out.speech_fallback);

    let mut system = SystemTts::new(FakeSpeechBridge::default());
    let out = system
        .synthesize(&TtsRequest::new("done").with_voice("compact"))
        .unwrap();
    assert!(out.speech_fallback);
    assert!(out.samples.is_empty());
    assert_eq!(out.audio_end_id, "system-0");
    assert_eq!(
        system.bridge().spoken,
        vec![("done".to_string(), Some("compact".to_string()))]
    );
    system.interrupt();
    assert_eq!(system.bridge().stops, 1);
}

#[test]
fn registry_permission_and_load_failure_contract() {
    let mut registry = ModelRegistry::new();
    registry.register("sensevoice", ModelKind::Stt);
    registry.begin_install("sensevoice").unwrap();
    registry
        .complete_install("sensevoice", Some("deadbeef"), Some("deadbeef"))
        .unwrap();
    assert_eq!(registry.state("sensevoice"), Some(ModelState::Installed));
    assert!(matches!(
        registry.begin_load("sensevoice", ModelPermission::Denied),
        Err(ModelError::PermissionDenied { .. })
    ));
    assert_eq!(registry.state("sensevoice"), Some(ModelState::Installed));
    registry
        .begin_load("sensevoice", ModelPermission::Granted)
        .unwrap();
    assert_eq!(registry.state("sensevoice"), Some(ModelState::Loading));
    registry.finish_load("sensevoice").unwrap();
    assert_eq!(registry.active(ModelKind::Stt), Some("sensevoice"));
}
