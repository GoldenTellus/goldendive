use std::collections::VecDeque;

use gd_agent::{PlanRequest, Planner, SessionConfig, StopReason};
use gd_core::FakeExecutor;
use gd_live::{
    dispatch_voice_turn, InterruptReason, LiveStopReason, RealtimeCommand, RealtimeEvent,
    TranscriptSource, VecEventSink, VoiceAgentOutcome, VoiceBridge, VoiceBridgeConfig,
    VoiceBridgeEvent, VoiceTurnRouter,
};
use gd_protocol::Mode;
use gd_stt::{
    samples_to_bytes, AudioFrame, FakeSpeechBridge, FakeStreamingAsr, FakeTts, FakeUtteranceScript,
    GateConfig, GateError, GatingMode, InputGate, PipelineConfig, SystemTts, VoicePipeline,
};

const RATE: u32 = 24_000;
const FRAME_SAMPLES: usize = 480;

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

fn frame(seq: u64, amplitude: i16) -> AudioFrame {
    AudioFrame::new(seq, seq * 20, RATE, vec![amplitude; FRAME_SAMPLES]).unwrap()
}

fn pipeline(asr: FakeStreamingAsr, gating: GatingMode, realtime: bool) -> VoicePipeline {
    let gate = InputGate::new(gating, realtime, GateConfig::default(), None).unwrap();
    VoicePipeline::new(PipelineConfig::default(), Box::new(asr), gate)
}

fn utterance_frames() -> Vec<AudioFrame> {
    let mut frames = Vec::new();
    for seq in 0..9 {
        let amplitude = if (2..6).contains(&seq) { 10_000 } else { 0 };
        frames.push(frame(seq, amplitude));
    }
    frames
}

#[tokio::test]
async fn local_pipeline_final_transcript_flows_to_agent_and_fake_executor() {
    let asr = FakeStreamingAsr::with_scripts([
        FakeUtteranceScript::new("open settings").with_partials(["open", "open settings"])
    ]);
    let mut bridge = VoiceBridge::new(
        VoiceBridgeConfig::default(),
        pipeline(asr, GatingMode::Continuous, false),
        Box::new(FakeTts::new()),
    );
    let mut events = Vec::new();
    for audio in utterance_frames() {
        events.extend(bridge.push_audio_frame(audio));
    }
    assert!(events.iter().any(|e| matches!(
        e,
        VoiceBridgeEvent::TranscriptPartial {
            source: TranscriptSource::LocalAsr,
            text,
            ..
        } if text == "open"
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        VoiceBridgeEvent::TranscriptFinal {
            source: TranscriptSource::LocalAsr,
            text,
            truncated: false,
            ..
        } if text == "open settings"
    )));
    let agent_turn = events
        .iter()
        .find_map(|e| match e {
            VoiceBridgeEvent::AgentTurn(turn) => Some(turn.clone()),
            _ => None,
        })
        .expect("agent turn from local final");
    assert_eq!(agent_turn.text, "open settings");
    assert_eq!(agent_turn.source, TranscriptSource::LocalAsr);
    assert!(agent_turn.at_ms > 0);

    // Vertical slice through the real agent session loop + fake planner/executor.
    let mut router = VoiceTurnRouter::new();
    let mut planner = ScriptedPlanner::new([Ok("say \"opening\"\ndone \"opened\"")]);
    let exec = FakeExecutor::new();
    let mut sink = VecEventSink::new();
    let outcome = dispatch_voice_turn(
        &mut router,
        &mut planner,
        &exec,
        &background_config(),
        &agent_turn,
        &mut sink,
    )
    .await;
    match outcome {
        VoiceAgentOutcome::Agent(session) => {
            assert_eq!(session.stop, StopReason::Done);
            assert_eq!(session.done.as_deref(), Some("opened"));
            assert_eq!(session.said, vec!["opening".to_string()]);
        }
        other => panic!("expected agent outcome, got {other:?}"),
    }
    assert_eq!(planner.seen, vec!["open settings"]);
    assert_eq!(exec.dispatched_ops(), vec!["control.say", "control.done"]);
}

#[tokio::test]
async fn provider_mode_forwards_gated_audio_commits_and_uses_provider_final() {
    let asr = FakeStreamingAsr::with_scripts([FakeUtteranceScript::new("local text")]);
    let cfg = VoiceBridgeConfig {
        forward_audio_to_provider: true,
        local_agent_turns: false,
        provider_agent_turns: true,
        ..VoiceBridgeConfig::default()
    };
    let mut bridge = VoiceBridge::new(
        cfg,
        pipeline(asr, GatingMode::Continuous, true),
        Box::new(FakeTts::new()),
    );
    let mut events = Vec::new();
    for audio in utterance_frames() {
        events.extend(bridge.push_audio_frame(audio));
    }
    let appends: Vec<Vec<u8>> = events
        .iter()
        .filter_map(|e| match e {
            VoiceBridgeEvent::ProviderCommand(RealtimeCommand::AppendAudio(pcm)) => {
                Some(pcm.clone())
            }
            _ => None,
        })
        .collect();
    assert_eq!(appends.len(), 9);
    assert!(appends.iter().all(|pcm| pcm.len() == FRAME_SAMPLES * 2));
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(
                e,
                VoiceBridgeEvent::ProviderCommand(RealtimeCommand::CommitAudio)
            ))
            .count(),
        1
    );
    // Local final is still observable, but no local AgentTurn is emitted.
    assert!(events.iter().any(|e| matches!(
        e,
        VoiceBridgeEvent::TranscriptFinal {
            source: TranscriptSource::LocalAsr,
            ..
        }
    )));
    assert!(!events
        .iter()
        .any(|e| matches!(e, VoiceBridgeEvent::AgentTurn(_))));

    // Provider transcript drives the agent turn.
    let mut provider_events = Vec::new();
    provider_events.extend(bridge.on_provider_event(RealtimeEvent::UserTranscript {
        text: "open".into(),
        is_final: false,
    }));
    provider_events.extend(bridge.on_provider_event(RealtimeEvent::UserTranscript {
        text: "open settings".into(),
        is_final: true,
    }));
    assert!(provider_events.iter().any(|e| matches!(
        e,
        VoiceBridgeEvent::TranscriptPartial {
            source: TranscriptSource::ProviderRealtime,
            text,
            ..
        } if text == "open"
    )));
    let provider_turn = provider_events
        .iter()
        .find_map(|e| match e {
            VoiceBridgeEvent::AgentTurn(turn) => Some(turn.clone()),
            _ => None,
        })
        .expect("provider agent turn");
    assert_eq!(provider_turn.text, "open settings");
    assert_eq!(provider_turn.source, TranscriptSource::ProviderRealtime);

    let mut router = VoiceTurnRouter::new();
    let mut planner = ScriptedPlanner::new([Ok("say \"ok\"\ndone \"ok\"")]);
    let exec = FakeExecutor::new();
    let mut sink = VecEventSink::new();
    let outcome = dispatch_voice_turn(
        &mut router,
        &mut planner,
        &exec,
        &background_config(),
        &provider_turn,
        &mut sink,
    )
    .await;
    assert!(matches!(outcome, VoiceAgentOutcome::Agent(_)));
    assert_eq!(exec.dispatched_ops(), vec!["control.say", "control.done"]);
}

#[test]
fn provider_audio_tts_chunks_and_barge_in_truncation() {
    let asr = FakeStreamingAsr::new();
    let mut bridge = VoiceBridge::new(
        VoiceBridgeConfig::default(),
        pipeline(asr, GatingMode::Continuous, true),
        Box::new(FakeTts::new()),
    );

    // Provider audio delta of 960 samples (40 ms) -> two 20 ms chunks + AudioDone.
    let samples = vec![123i16; 960];
    let events = bridge.on_provider_event(RealtimeEvent::AudioDelta {
        bytes: samples_to_bytes(&samples),
        response_id: Some("r1".into()),
        item_id: Some("item-1".into()),
    });
    assert_eq!(events.len(), 2);
    for event in &events {
        match event {
            VoiceBridgeEvent::AudioOut {
                audio_end_id,
                samples,
                sample_rate_hz,
                speech_fallback,
                final_chunk,
            } => {
                assert_eq!(audio_end_id.as_deref(), Some("item-1"));
                assert_eq!(samples.len(), 480);
                assert_eq!(*sample_rate_hz, RATE);
                assert!(!speech_fallback);
                assert!(!final_chunk);
            }
            other => panic!("unexpected event {other:?}"),
        }
    }
    let done = bridge.on_provider_event(RealtimeEvent::AudioDone {
        response_id: Some("r1".into()),
        item_id: Some("item-1".into()),
    });
    assert_eq!(
        done,
        vec![VoiceBridgeEvent::AudioEnded {
            audio_end_id: "item-1".into()
        }]
    );

    // Barge-in while provider audio is playing -> cancel + truncate at 20 ms.
    let _ = bridge.on_provider_event(RealtimeEvent::ResponseStarted {
        response_id: Some("r2".into()),
    });
    let playing = bridge.on_provider_event(RealtimeEvent::AudioDelta {
        bytes: samples_to_bytes(&[7i16; 480]),
        response_id: Some("r2".into()),
        item_id: Some("item-2".into()),
    });
    assert_eq!(playing.len(), 1);
    let barge = bridge.on_provider_event(RealtimeEvent::SpeechStarted);
    assert_eq!(
        barge.first(),
        Some(&VoiceBridgeEvent::ProviderSpeechStarted)
    );
    assert!(barge.contains(&VoiceBridgeEvent::ProviderCommand(
        RealtimeCommand::CancelResponse {
            item_id: Some("item-2".into()),
            audio_end_ms: Some(20),
        }
    )));
    assert!(barge.contains(&VoiceBridgeEvent::BargeInCancelled {
        reason: InterruptReason::BargeIn,
    }));

    // Local TTS chunks and interrupt.
    let tts_events = bridge.speak("hello");
    let chunks: Vec<&VoiceBridgeEvent> = tts_events
        .iter()
        .filter(|e| matches!(e, VoiceBridgeEvent::AudioOut { .. }))
        .collect();
    assert_eq!(chunks.len(), 5);
    assert!(chunks.iter().all(|e| matches!(
        e,
        VoiceBridgeEvent::AudioOut {
            speech_fallback: false,
            ..
        }
    )));
    assert!(matches!(
        chunks.last(),
        Some(VoiceBridgeEvent::AudioOut {
            final_chunk: true,
            ..
        })
    ));
    assert!(tts_events.contains(&VoiceBridgeEvent::AudioEnded {
        audio_end_id: "tts-0".into()
    }));
    assert!(bridge.tts_is_speaking());
    let cancel = bridge.barge_in(InterruptReason::BargeIn);
    assert!(cancel.contains(&VoiceBridgeEvent::ProviderCommand(
        RealtimeCommand::CancelResponse {
            item_id: None,
            audio_end_ms: Some(0),
        }
    )));
    assert!(!bridge.tts_is_speaking());
}

#[test]
fn system_tts_fallback_emits_speech_fallback_and_audio_end_id() {
    let asr = FakeStreamingAsr::new();
    let mut bridge = VoiceBridge::new(
        VoiceBridgeConfig::default(),
        pipeline(asr, GatingMode::Continuous, false),
        Box::new(SystemTts::new(FakeSpeechBridge::default())),
    );
    let events = bridge.speak("done");
    assert_eq!(events.len(), 2);
    assert!(matches!(
        &events[0],
        VoiceBridgeEvent::AudioOut {
            audio_end_id: Some(id),
            samples,
            speech_fallback: true,
            final_chunk: true,
            ..
        } if id == "system-0" && samples.is_empty()
    ));
    assert_eq!(
        events[1],
        VoiceBridgeEvent::AudioEnded {
            audio_end_id: "system-0".into()
        }
    );
}

#[test]
fn mute_and_reconnect_events_cancel_and_never_queue_audio() {
    let asr = FakeStreamingAsr::new();
    let mut bridge = VoiceBridge::new(
        VoiceBridgeConfig::default(),
        pipeline(asr, GatingMode::Continuous, true),
        Box::new(FakeTts::new()),
    );
    let _ = bridge.speak("hello");
    assert!(bridge.tts_is_speaking());
    let muted = bridge.set_muted(true);
    assert_eq!(
        muted,
        vec![
            VoiceBridgeEvent::ProviderCommand(RealtimeCommand::SetMuted(true)),
            VoiceBridgeEvent::BargeInCancelled {
                reason: InterruptReason::Muted
            }
        ]
    );
    assert!(bridge.is_muted());
    assert!(!bridge.tts_is_speaking());
    assert!(bridge.push_audio_frame(frame(0, 10_000)).is_empty());
    assert!(bridge
        .on_provider_event(RealtimeEvent::UserTranscript {
            text: "ignored".into(),
            is_final: true,
        })
        .is_empty());
    assert!(bridge
        .on_provider_event(RealtimeEvent::AudioDelta {
            bytes: vec![0; 960],
            response_id: None,
            item_id: None,
        })
        .is_empty());
    // Mute roundtrip interruption is not duplicated.
    assert!(bridge
        .on_provider_event(RealtimeEvent::Interrupted {
            reason: InterruptReason::Muted,
        })
        .is_empty());

    assert_eq!(
        bridge.set_muted(false),
        vec![VoiceBridgeEvent::ProviderCommand(
            RealtimeCommand::SetMuted(false)
        )]
    );
    assert!(!bridge.is_muted());

    // Reconnect surfaces revalidate/replay flags and emits no buffered audio.
    let reconnect = bridge.on_provider_event(RealtimeEvent::Reconnecting {
        attempt: 2,
        delay_ms: 2_000,
        revalidate: true,
        replay: false,
    });
    assert_eq!(
        reconnect,
        vec![VoiceBridgeEvent::ReconnectRequired {
            attempt: 2,
            delay_ms: 2_000,
            revalidate: true,
            replay: false
        }]
    );
    assert_eq!(
        bridge.on_provider_event(RealtimeEvent::Reconnected { attempt: 2 }),
        vec![VoiceBridgeEvent::Reconnected { attempt: 2 }]
    );
    assert_eq!(
        bridge.on_provider_event(RealtimeEvent::Error {
            code: Some("bad".into()),
            message: "oops".into(),
        }),
        vec![VoiceBridgeEvent::ProviderError {
            code: Some("bad".into()),
            message: "oops".into()
        }]
    );
    assert_eq!(
        bridge.on_provider_event(RealtimeEvent::Closed {
            code: Some(1000),
            reason: "bye".into(),
        }),
        vec![VoiceBridgeEvent::ProviderClosed {
            code: Some(1000),
            reason: "bye".into()
        }]
    );
    assert_eq!(
        bridge.on_provider_event(RealtimeEvent::Stopped {
            reason: LiveStopReason::Cancelled,
        }),
        vec![VoiceBridgeEvent::ProviderStopped {
            reason: LiveStopReason::Cancelled
        }]
    );
}

#[test]
fn ptt_release_flushes_and_realtime_retires_ptt() {
    let asr = FakeStreamingAsr::with_scripts([FakeUtteranceScript::new("press enter")]);
    let mut bridge = VoiceBridge::new(
        VoiceBridgeConfig::default(),
        pipeline(asr, GatingMode::PushToTalk, false),
        Box::new(FakeTts::new()),
    );
    assert!(bridge.set_ptt(true).is_empty());
    let mut events = Vec::new();
    for seq in 0..5 {
        events.extend(bridge.push_audio_frame(frame(seq, 10_000)));
    }
    assert!(bridge.is_speaking());
    let release = bridge.set_ptt(false);
    events.extend(release);
    assert!(events.iter().any(|e| matches!(
        e,
        VoiceBridgeEvent::TranscriptFinal { text, .. } if text == "press enter"
    )));
    assert!(events
        .iter()
        .any(|e| matches!(e, VoiceBridgeEvent::AgentTurn(_))));
    assert_eq!(
        bridge.set_realtime(true),
        Err(GateError::PttRetiredInRealtime)
    );
    assert!(bridge.ptt_retired());
    assert_eq!(bridge.gate_mode(), GatingMode::Continuous);
    let after = bridge.push_audio_frame(frame(5, 10_000));
    assert!(!after.is_empty());
}

#[test]
fn provider_audio_events_do_not_duplicate_interrupt_after_barge_in() {
    let asr = FakeStreamingAsr::new();
    let mut bridge = VoiceBridge::new(
        VoiceBridgeConfig::default(),
        pipeline(asr, GatingMode::Continuous, true),
        Box::new(FakeTts::new()),
    );
    let _ = bridge.speak("assistant line");
    let barge = bridge.barge_in(InterruptReason::BargeIn);
    assert!(barge.contains(&VoiceBridgeEvent::BargeInCancelled {
        reason: InterruptReason::BargeIn,
    }));
    // A server-side interruption arriving late still cancels playback cleanly.
    let server = bridge.on_provider_event(RealtimeEvent::Interrupted {
        reason: InterruptReason::Server,
    });
    assert_eq!(
        server,
        vec![VoiceBridgeEvent::BargeInCancelled {
            reason: InterruptReason::Server
        }]
    );
}
