use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use gd_macos_client::{HelperTransport, MacosHelperClient, PlatformError};
use gd_stt::{
    samples_to_bytes, AudioCapture, AudioError, CaptureError, FakeStreamingAsr,
    FakeUtteranceScript, GateConfig, GatingMode, HelperAudioCapture, HelperAudioPlayback,
    HelperCaptureConfig, HelperSpeechBridge, HelperTts, InputGate, PipelineConfig, PipelineEvent,
    PlaybackStopReason, SegmentConfig, SpeechEndKind, SystemTts, TtsEngine, TtsError, TtsRequest,
    VoicePipeline, MAX_HELPER_PLAY_PCM_BYTES,
};
use serde_json::{json, Value};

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

type Script = Box<dyn FnMut(&Value) -> Result<String, PlatformError> + Send>;

struct FakeJsonlTransport {
    expected_auth: Option<String>,
    sent: Arc<Mutex<Vec<Value>>>,
    incoming: VecDeque<String>,
    script: Script,
}

impl FakeJsonlTransport {
    fn new<F>(script: F) -> Self
    where
        F: FnMut(&Value) -> Result<String, PlatformError> + Send + 'static,
    {
        Self {
            expected_auth: None,
            sent: Arc::new(Mutex::new(Vec::new())),
            incoming: VecDeque::new(),
            script: Box::new(script),
        }
    }

    fn with_auth(mut self, token: &str) -> Self {
        self.expected_auth = Some(token.to_string());
        self
    }

    fn sent_handle(&self) -> Arc<Mutex<Vec<Value>>> {
        Arc::clone(&self.sent)
    }
}

impl HelperTransport for FakeJsonlTransport {
    fn send_line(&mut self, line: &str) -> Result<(), PlatformError> {
        let request: Value = serde_json::from_str(line)
            .map_err(|error| PlatformError::Protocol(format!("bad request json: {error}")))?;
        self.sent.lock().unwrap().push(request.clone());
        let id = request["id"].as_u64().unwrap_or(0);
        if let Some(expected) = &self.expected_auth {
            if request.get("auth").and_then(Value::as_str) != Some(expected.as_str()) {
                let reply = json!({
                    "id": id,
                    "ok": false,
                    "code": "auth_failed",
                    "error": "auth_failed: missing or invalid auth token"
                });
                self.incoming.push_back(reply.to_string());
                return Ok(());
            }
        }
        let reply = (self.script)(&request)?;
        self.incoming.push_back(reply);
        Ok(())
    }

    fn recv_line(&mut self) -> Result<String, PlatformError> {
        self.incoming
            .pop_front()
            .ok_or_else(|| PlatformError::Io("no scripted reply".into()))
    }
}

struct QueueTransport {
    sent: Arc<Mutex<Vec<Value>>>,
    incoming: VecDeque<String>,
    expected_auth: Option<String>,
}

impl HelperTransport for QueueTransport {
    fn send_line(&mut self, line: &str) -> Result<(), PlatformError> {
        let request: Value = serde_json::from_str(line)
            .map_err(|error| PlatformError::Protocol(format!("bad request json: {error}")))?;
        self.sent.lock().unwrap().push(request.clone());
        if let Some(expected) = &self.expected_auth {
            assert_eq!(
                request.get("auth").and_then(Value::as_str),
                Some(expected.as_str())
            );
        }
        Ok(())
    }

    fn recv_line(&mut self) -> Result<String, PlatformError> {
        self.incoming
            .pop_front()
            .ok_or_else(|| PlatformError::Io("no scripted reply".into()))
    }
}

fn ok_reply(request: &Value, payload: Value) -> String {
    let mut map = payload.as_object().cloned().unwrap_or_default();
    map.insert("id".into(), json!(request["id"].as_u64().unwrap_or(0)));
    map.insert("ok".into(), json!(true));
    Value::Object(map).to_string()
}

fn error_reply(request: &Value, code: &str, message: &str) -> String {
    json!({
        "id": request["id"].as_u64().unwrap_or(0),
        "ok": false,
        "code": code,
        "error": message
    })
    .to_string()
}

fn start_payload(sample_rate: u32, frame_ms: u32, max_queue_frames: usize) -> Value {
    let frame_samples = (sample_rate as usize * frame_ms as usize) / 1000;
    json!({
        "capture": true,
        "permission": "granted",
        "state": "running",
        "active": true,
        "sample_rate": sample_rate,
        "frame_ms": frame_ms,
        "frame_samples": frame_samples,
        "max_queue_frames": max_queue_frames,
        "queued_frames": 0
    })
}

fn frame_json(seq: u64, amplitude: i16, rate: u32, samples: usize) -> Value {
    let pcm_samples = vec![amplitude; samples];
    let bytes = samples_to_bytes(&pcm_samples);
    let encoded = b64_encode(&bytes);
    json!({
        "seq": seq,
        "timestamp_ms": seq * 20,
        "sample_rate": rate,
        "samples": samples,
        "bytes": bytes.len(),
        "rms": 0.0,
        "pcm": encoded
    })
}

fn capture_client<F>(
    script: F,
    auth: Option<&str>,
) -> (
    HelperAudioCapture<MacosHelperClient<FakeJsonlTransport>>,
    Arc<Mutex<Vec<Value>>>,
)
where
    F: FnMut(&Value) -> Result<String, PlatformError> + Send + 'static,
{
    let transport = match auth {
        Some(token) => FakeJsonlTransport::new(script).with_auth(token),
        None => FakeJsonlTransport::new(script),
    };
    let sent = transport.sent_handle();
    let client = match auth {
        Some(token) => MacosHelperClient::new(transport).with_auth(token),
        None => MacosHelperClient::new(transport),
    };
    (
        HelperAudioCapture::new(client, HelperCaptureConfig::default()),
        sent,
    )
}

fn sent_ops(sent: &Arc<Mutex<Vec<Value>>>) -> Vec<String> {
    sent.lock()
        .unwrap()
        .iter()
        .filter_map(|request| request["op"].as_str().map(str::to_string))
        .collect()
}

#[test]
fn helper_capture_yields_frames_through_vad_and_pipeline() {
    let frames: Vec<Value> = (0..9)
        .map(|seq| {
            let amplitude = if (2..6).contains(&seq) { 10_000 } else { 0 };
            frame_json(seq, amplitude, RATE, FRAME_SAMPLES)
        })
        .collect();
    let queue = Arc::new(Mutex::new(VecDeque::from(frames)));
    let script_queue = Arc::clone(&queue);
    let transport = FakeJsonlTransport::new(move |request| {
        let op = request["op"].as_str().unwrap_or_default();
        match op {
            "audio.capture.start" => {
                let rate = request["sample_rate"].as_u64().unwrap() as u32;
                let frame_ms = request["frame_ms"].as_u64().unwrap() as u32;
                let max_queue = request["max_queue_frames"].as_u64().unwrap() as usize;
                Ok(ok_reply(request, start_payload(rate, frame_ms, max_queue)))
            }
            "audio.capture.read" => {
                let max_frames = request["max_frames"].as_u64().unwrap_or(32) as usize;
                let mut state = script_queue.lock().unwrap();
                let mut frames = Vec::new();
                while frames.len() < max_frames {
                    match state.pop_front() {
                        Some(frame) => frames.push(frame),
                        None => break,
                    }
                }
                let frame_count = frames.len();
                let remaining = state.len();
                Ok(ok_reply(
                    request,
                    json!({
                        "frames": frames,
                        "frame_count": frame_count,
                        "remaining_frames": remaining,
                        "remaining_bytes": remaining * FRAME_SAMPLES * 2,
                        "active": true,
                        "state": "running",
                        "last_error": null
                    }),
                ))
            }
            "audio.capture.stop" => Ok(ok_reply(
                request,
                json!({
                    "stopped": true,
                    "partial_samples_flushed": 0,
                    "state": "idle",
                    "active": false,
                    "queued_frames": 0,
                    "queued_samples": 0,
                    "queued_bytes": 0
                }),
            )),
            "audio.capture.cancel" => Ok(ok_reply(
                request,
                json!({
                    "cancelled": true,
                    "was_active": true,
                    "discarded_frames": 0,
                    "discarded_samples": 0,
                    "discarded_bytes": 0,
                    "partial_samples_discarded": 0,
                    "state": "idle",
                    "active": false
                }),
            )),
            other => panic!("unexpected op {other}"),
        }
    })
    .with_auth("secret-token");
    let sent = transport.sent_handle();
    let client = MacosHelperClient::new(transport).with_auth("secret-token");
    let mut capture = HelperAudioCapture::new(client, HelperCaptureConfig::default());

    let asr = FakeStreamingAsr::with_scripts([
        FakeUtteranceScript::new("reload the page").with_partials(["reload", "reload the"])
    ]);
    let gate = InputGate::new(GatingMode::Continuous, false, GateConfig::default(), None).unwrap();
    let cfg = PipelineConfig {
        sample_rate_hz: RATE,
        segment: SegmentConfig {
            min_speech_ms: 40,
            ..SegmentConfig::default()
        },
        ..PipelineConfig::default()
    };
    let mut pipeline = VoicePipeline::new(cfg, Box::new(asr), gate);
    let start = capture.start().unwrap();
    assert!(start.active);
    assert_eq!(start.frame_samples, FRAME_SAMPLES);
    assert!(capture.is_active());

    let mut events = Vec::new();
    let mut frame_count = 0;
    while let Some(frame) = capture.next_helper_frame().unwrap() {
        assert_eq!(frame.sample_rate_hz, RATE);
        assert_eq!(frame.samples.len(), FRAME_SAMPLES);
        frame_count += 1;
        events.extend(pipeline.push_frame(frame));
    }
    assert_eq!(frame_count, 9);
    assert!(matches!(
        events.first(),
        Some(PipelineEvent::SpeechStarted {
            utterance_id: 1,
            started_at_ms: 0
        })
    ));
    let partials: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            PipelineEvent::TranscriptPartial { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(partials, vec!["reload", "reload the"]);
    assert!(events.iter().any(|event| matches!(
        event,
        PipelineEvent::TranscriptFinal {
            utterance_id: 1,
            text,
            audio_ms: 180,
            truncated: false
        } if text == "reload the page"
    )));

    let stop = capture.stop_capture().unwrap();
    assert!(stop.stopped);
    let cancel = capture.cancel().unwrap();
    assert!(cancel.cancelled);
    assert!(!capture.is_active());

    let requests = sent.lock().unwrap().clone();
    assert!(requests
        .iter()
        .all(|request| request["auth"] == "secret-token"));
    assert_eq!(
        sent_ops(&sent),
        vec![
            "audio.capture.start",
            "audio.capture.read",
            "audio.capture.read",
            "audio.capture.stop",
            "audio.capture.cancel",
        ]
    );
    let start_request = requests
        .iter()
        .find(|request| request["op"] == "audio.capture.start")
        .unwrap();
    assert_eq!(start_request["sample_rate"], RATE);
    assert_eq!(start_request["frame_ms"], 20);
    assert_eq!(start_request["max_queue_frames"], 64);
}

#[test]
fn capture_trait_auto_starts_and_maps_helper_errors() {
    let script = |request: &Value| {
        let op = request["op"].as_str().unwrap_or_default();
        match op {
            "audio.capture.start" => Ok(ok_reply(request, start_payload(RATE, 20, 64))),
            "audio.capture.read" => {
                let frame = frame_json(0, 100, RATE, FRAME_SAMPLES);
                Ok(ok_reply(
                    request,
                    json!({
                        "frames": [frame],
                        "frame_count": 1,
                        "remaining_frames": 0,
                        "remaining_bytes": 0,
                        "active": true,
                        "state": "running"
                    }),
                ))
            }
            "audio.capture.cancel" => Ok(ok_reply(
                request,
                json!({"cancelled": true, "was_active": true}),
            )),
            other => panic!("unexpected op {other}"),
        }
    };
    let (mut capture, sent) = capture_client(script, Some("token"));
    let frame = capture.next_frame().unwrap().expect("first frame");
    assert_eq!(frame.samples.len(), FRAME_SAMPLES);
    assert_eq!(frame.samples[0], 100);
    assert_eq!(
        sent_ops(&sent),
        vec!["audio.capture.start", "audio.capture.read"]
    );
    capture.stop();
    assert!(!capture.is_active());
    assert_eq!(
        sent_ops(&sent),
        vec![
            "audio.capture.start",
            "audio.capture.read",
            "audio.capture.cancel"
        ]
    );

    // Permission denial maps to a structured AudioError through both APIs.
    let (mut capture, _) = capture_client(
        |request| {
            Ok(error_reply(
                request,
                "permission",
                "permission: microphone permission is not granted",
            ))
        },
        None,
    );
    assert_eq!(capture.start(), Err(AudioError::PermissionDenied));
    assert!(matches!(
        capture.next_frame(),
        Err(CaptureError::Helper(AudioError::PermissionDenied))
    ));
    let display = AudioError::PermissionDenied.to_string();
    assert!(!display.contains("permission:"));
}

#[test]
fn helper_error_and_transport_failures_map_to_audio_error() {
    let (mut capture, _) = capture_client(
        |request| Ok(error_reply(request, "auth_failed", "auth_failed: nope")),
        None,
    );
    assert_eq!(capture.start(), Err(AudioError::AuthFailed));
    assert_eq!(
        AudioError::AuthFailed.to_string(),
        "helper authentication failed"
    );

    let (mut capture, _) = capture_client(|_| Err(PlatformError::Timeout), None);
    assert_eq!(capture.start(), Err(AudioError::Timeout));

    let (mut capture, _) = capture_client(|_| Err(PlatformError::Auth("bad token".into())), None);
    assert_eq!(capture.start(), Err(AudioError::AuthFailed));

    let (mut capture, _) = capture_client(
        |_| Err(PlatformError::Io("connect helper socket: refused".into())),
        None,
    );
    assert!(matches!(
        capture.start(),
        Err(AudioError::Unavailable(message)) if !message.contains("token")
    ));

    let (mut capture, _) = capture_client(|_| Ok("not json".into()), None);
    assert!(matches!(capture.start(), Err(AudioError::Protocol(_))));

    let (mut capture, sent) = capture_client(
        |request| {
            if request["op"] == "audio.capture.start" {
                Ok(ok_reply(request, start_payload(RATE, 20, 64)))
            } else if request["op"] == "audio.permission.request" {
                Ok(ok_reply(
                    request,
                    json!({"microphone": "granted", "granted": true, "prompted": true}),
                ))
            } else {
                panic!("unexpected op {}", request["op"])
            }
        },
        None,
    );
    let permission = capture.request_permission(1_500).unwrap();
    assert_eq!(permission.microphone, "granted");
    assert!(permission.granted);
    assert!(permission.prompted);
    assert_eq!(
        capture.request_permission(50).unwrap_err().to_string(),
        "invalid audio arguments: timeout_ms must be between 100 and 60000"
    );
    let requests = sent.lock().unwrap().clone();
    let permission_request = requests
        .iter()
        .find(|request| request["op"] == "audio.permission.request")
        .unwrap();
    assert_eq!(permission_request["timeout_ms"], 1_500);
    assert_eq!(requests.len(), 1);

    let (mut capture, _) = capture_client(
        |request| {
            Ok(ok_reply(
                request,
                json!({"permissions": {"microphone": "granted", "granted": true}, "speech": {"speaking": false}}),
            ))
        },
        None,
    );
    let status = capture.status().unwrap();
    assert_eq!(status.microphone.as_deref(), Some("granted"));
    assert!(status.permission_granted);
    assert!(!status.speech.speaking);
}

fn capture_read_error(payload: Value) -> CaptureError {
    capture_read_error_with_config(payload, HelperCaptureConfig::default())
}

fn capture_read_error_with_config(payload: Value, config: HelperCaptureConfig) -> CaptureError {
    let transport = FakeJsonlTransport::new(move |request| match request["op"].as_str() {
        Some("audio.capture.start") => {
            let rate = request["sample_rate"].as_u64().unwrap() as u32;
            let frame_ms = request["frame_ms"].as_u64().unwrap() as u32;
            let max_queue = request["max_queue_frames"].as_u64().unwrap() as usize;
            Ok(ok_reply(request, start_payload(rate, frame_ms, max_queue)))
        }
        Some("audio.capture.read") => Ok(ok_reply(request, payload.clone())),
        other => panic!("unexpected op {other:?}"),
    });
    let client = MacosHelperClient::new(transport);
    let mut capture = HelperAudioCapture::new(client, config);
    capture.start().unwrap();
    capture.next_frame().unwrap_err()
}

#[test]
fn helper_capture_rejects_malformed_base64_and_bounds() {
    let base_frame = frame_json(0, 100, RATE, FRAME_SAMPLES);
    let mut bad_b64 = base_frame.clone();
    bad_b64["pcm"] = json!("!!!not-base64!!!");
    assert!(matches!(
        capture_read_error(json!({
            "frames": [bad_b64],
            "frame_count": 1,
            "remaining_frames": 0,
            "remaining_bytes": 0,
            "active": true,
            "state": "running"
        })),
        CaptureError::Helper(AudioError::Protocol(_))
    ));

    let mut bad_padding = base_frame.clone();
    bad_padding["pcm"] = json!("AA=A");
    assert!(matches!(
        capture_read_error(json!({"frames": [bad_padding], "frame_count": 1})),
        CaptureError::Helper(AudioError::Protocol(_))
    ));

    let oversized = b64_encode(&vec![0u8; 2_000]);
    let mut oversized_frame = base_frame.clone();
    oversized_frame["pcm"] = json!(oversized);
    assert!(matches!(
        capture_read_error(json!({
            "frames": [oversized_frame],
            "frame_count": 1,
            "remaining_frames": 0,
            "remaining_bytes": 0,
            "active": true
        })),
        CaptureError::Helper(AudioError::PayloadTooLarge { .. })
    ));

    let odd = b64_encode(&[1, 2, 3]);
    let mut odd_frame = base_frame.clone();
    odd_frame["pcm"] = json!(odd);
    assert!(matches!(
        capture_read_error(json!({
            "frames": [odd_frame],
            "frame_count": 1,
            "remaining_frames": 0,
            "active": true
        })),
        CaptureError::Helper(AudioError::Protocol(_))
    ));

    let mut bad_bytes = base_frame.clone();
    bad_bytes["bytes"] = json!(123);
    assert!(matches!(
        capture_read_error(json!({
            "frames": [bad_bytes],
            "frame_count": 1,
            "remaining_frames": 0,
            "active": true
        })),
        CaptureError::Helper(AudioError::Protocol(_))
    ));

    let mut bad_samples = base_frame.clone();
    bad_samples["samples"] = json!(479);
    assert!(matches!(
        capture_read_error(json!({
            "frames": [bad_samples],
            "frame_count": 1,
            "remaining_frames": 0,
            "active": true
        })),
        CaptureError::Helper(AudioError::Protocol(_))
    ));

    let mut bad_rate = base_frame.clone();
    bad_rate["sample_rate"] = json!(16_000);
    assert!(matches!(
        capture_read_error(json!({
            "frames": [bad_rate],
            "frame_count": 1,
            "remaining_frames": 0,
            "active": true
        })),
        CaptureError::Helper(AudioError::Protocol(_))
    ));

    let too_many = json!({
        "frames": [base_frame, frame_json(1, 100, RATE, FRAME_SAMPLES)],
        "frame_count": 2,
        "remaining_frames": 0,
        "active": true
    });
    let cfg = HelperCaptureConfig {
        max_frames_per_read: 1,
        ..HelperCaptureConfig::default()
    };
    assert!(matches!(
        capture_read_error_with_config(too_many, cfg),
        CaptureError::Helper(AudioError::Protocol(_))
    ));

    assert!(matches!(
        capture_read_error(json!({
            "frames": [],
            "frame_count": 0,
            "remaining_frames": 2,
            "remaining_bytes": 0,
            "active": true
        })),
        CaptureError::Helper(AudioError::Protocol(_))
    ));

    assert!(matches!(
        capture_read_error(json!({"frame_count": 0, "active": true})),
        CaptureError::Helper(AudioError::Protocol(_))
    ));

    assert!(matches!(
        capture_read_error(json!({
            "frames": [{"seq": 0, "timestamp_ms": 0, "sample_rate": RATE}],
            "frame_count": 1,
            "remaining_frames": 0,
            "active": true
        })),
        CaptureError::Helper(AudioError::Protocol(_))
    ));
}

struct TtsScriptState {
    statuses: VecDeque<Value>,
    voices_payload: Value,
    speak_count: u64,
}

fn tts_client(
    script: impl FnMut(&Value) -> Result<String, PlatformError> + Send + 'static,
    auth: Option<&str>,
) -> (
    HelperTts<MacosHelperClient<FakeJsonlTransport>>,
    Arc<Mutex<Vec<Value>>>,
) {
    let transport = match auth {
        Some(token) => FakeJsonlTransport::new(script).with_auth(token),
        None => FakeJsonlTransport::new(script),
    };
    let sent = transport.sent_handle();
    let client = match auth {
        Some(token) => MacosHelperClient::new(transport).with_auth(token),
        None => MacosHelperClient::new(transport),
    };
    (HelperTts::new(client), sent)
}

#[test]
fn helper_tts_speak_stop_poll_end_and_voices() {
    let state = Arc::new(Mutex::new(TtsScriptState {
        statuses: VecDeque::from([
            json!({"speech": {"speaking": true, "last_event": "started", "last_audio_end_id": null}}),
            json!({
                "speech": {
                    "speaking": false,
                    "last_event": "finished",
                    "last_event_utterance_id": "speech-1",
                    "last_audio_end_id": "system-1"
                }
            }),
        ]),
        voices_payload: json!({
            "voices": [
                {"id": "com.apple.voice.compact.en-US.Samantha", "name": "Samantha", "language": "en-US", "quality": "compact"}
            ],
            "count": 1,
            "total": 1,
            "limit": 2
        }),
        speak_count: 0,
    }));
    let script_state = Arc::clone(&state);
    let (mut tts, sent) = tts_client(
        move |request| {
            let op = request["op"].as_str().unwrap_or_default();
            match op {
                "tts.speak" => {
                    let mut state = script_state.lock().unwrap();
                    state.speak_count += 1;
                    Ok(ok_reply(
                        request,
                        json!({
                            "speech_fallback": true,
                            "utterance_id": format!("speech-{}", state.speak_count),
                            "audio_end_id": format!("system-{}", state.speak_count),
                            "speaking": true
                        }),
                    ))
                }
                "audio.status" => {
                    let mut state = script_state.lock().unwrap();
                    let payload = state.statuses.pop_front().unwrap_or_else(|| {
                        json!({"speech": {"speaking": false, "last_event": null, "last_audio_end_id": null}})
                    });
                    Ok(ok_reply(request, payload))
                }
                "tts.stop" => Ok(ok_reply(
                    request,
                    json!({
                        "stopped": true,
                        "utterance_id": "speech-1",
                        "audio_end_id": "system-1",
                        "reason": request["reason"],
                        "boundary": request["boundary"],
                        "speaking": false,
                        "speech_fallback": true
                    }),
                )),
                "tts.voices" => {
                    let payload = script_state.lock().unwrap().voices_payload.clone();
                    Ok(ok_reply(request, payload))
                }
                other => panic!("unexpected op {other}"),
            }
        },
        Some("tts-secret"),
    );

    let out = tts
        .synthesize(&TtsRequest::new("hello secret text").with_voice("en-US"))
        .unwrap();
    assert!(out.speech_fallback);
    assert!(out.samples.is_empty());
    assert_eq!(out.audio_end_id, "system-1");
    assert!(tts.is_speaking());
    assert_eq!(tts.last_utterance_id(), Some("speech-1"));
    assert_eq!(tts.last_audio_end_id(), Some("system-1"));

    let requests = sent.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["op"], "tts.speak");
    assert_eq!(requests[0]["auth"], "tts-secret");
    assert_eq!(requests[0]["text"], "hello secret text");
    assert_eq!(requests[0]["voice"], "en-US");

    // Polls status once while speaking, then observes the matching finished event.
    assert_eq!(tts.poll_audio_end().unwrap(), None);
    let end = tts.poll_audio_end().unwrap().expect("speech end");
    assert_eq!(end.audio_end_id, "system-1");
    assert_eq!(end.utterance_id.as_deref(), Some("speech-1"));
    assert_eq!(end.kind, SpeechEndKind::Finished);
    assert!(!tts.is_speaking());
    assert_eq!(tts.poll_audio_end().unwrap(), None);
    let status_calls = sent
        .lock()
        .unwrap()
        .iter()
        .filter(|request| request["op"] == "audio.status")
        .count();
    assert_eq!(status_calls, 2);

    let stopped = tts.stop_with_reason("barge_in", "immediate").unwrap();
    assert!(stopped.stopped);
    assert!(!stopped.speaking);
    let stop_request = sent
        .lock()
        .unwrap()
        .iter()
        .find(|request| request["op"] == "tts.stop")
        .cloned()
        .unwrap();
    assert_eq!(stop_request["reason"], "barge_in");
    assert_eq!(stop_request["boundary"], "immediate");

    let voices = tts.voices(Some("en-US"), Some(2)).unwrap();
    assert_eq!(voices.count, 1);
    assert_eq!(voices.voices[0].name, "Samantha");
    let voices_request = sent
        .lock()
        .unwrap()
        .iter()
        .find(|request| request["op"] == "tts.voices")
        .cloned()
        .unwrap();
    assert_eq!(voices_request["language"], "en-US");
    assert_eq!(voices_request["limit"], 2);

    tts.synthesize(&TtsRequest::new("stop me")).unwrap();
    tts.interrupt();
    assert!(!tts.is_speaking());
    let last_stop = sent
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|request| request["op"] == "tts.stop")
        .cloned()
        .unwrap();
    assert_eq!(last_stop["reason"], "interrupt");
}

#[test]
fn helper_speech_bridge_implements_system_speech_bridge() {
    let transport = FakeJsonlTransport::new(|request| match request["op"].as_str() {
        Some("tts.speak") => Ok(ok_reply(
            request,
            json!({
                "speech_fallback": true,
                "utterance_id": "speech-1",
                "audio_end_id": "system-1",
                "speaking": true
            }),
        )),
        Some("tts.stop") => Ok(ok_reply(
            request,
            json!({
                "stopped": true,
                "utterance_id": "speech-1",
                "audio_end_id": "system-1",
                "reason": "stop",
                "boundary": "immediate",
                "speaking": false,
                "speech_fallback": true
            }),
        )),
        other => panic!("unexpected op {other:?}"),
    })
    .with_auth("bridge-token");
    let sent = transport.sent_handle();
    let client = MacosHelperClient::new(transport).with_auth("bridge-token");
    let mut system = SystemTts::new(HelperSpeechBridge::new(client));
    let out = system
        .synthesize(&TtsRequest::new("done").with_voice("compact"))
        .unwrap();
    assert!(out.speech_fallback);
    assert!(out.samples.is_empty());
    assert_eq!(out.audio_end_id, "system-0");
    assert_eq!(system.bridge().last_audio_end_id(), Some("system-1"));
    assert_eq!(system.bridge().last_utterance_id(), Some("speech-1"));
    system.interrupt();
    assert_eq!(system.bridge().last_error(), None);
    assert_eq!(sent_ops(&sent), vec!["tts.speak", "tts.stop"]);
    let requests = sent.lock().unwrap().clone();
    assert_eq!(requests[0]["text"], "done");
    assert_eq!(requests[0]["voice"], "compact");
    assert_eq!(requests[1]["reason"], "stop");
}

#[test]
fn helper_tts_maps_errors_and_validates_bounds() {
    let mut tts = tts_client(
        |request| {
            if request["op"] == "tts.speak" {
                Ok(error_reply(
                    request,
                    "denied",
                    "denied: audio output is muted",
                ))
            } else {
                panic!("unexpected op {}", request["op"])
            }
        },
        None,
    )
    .0;
    assert_eq!(
        tts.synthesize(&TtsRequest::new("hi")),
        Err(TtsError::Denied)
    );

    let mut tts = tts_client(
        |request| {
            if request["op"] == "tts.speak" {
                Ok(error_reply(
                    request,
                    "unsupported",
                    "unsupported: voice not available",
                ))
            } else {
                panic!("unexpected op {}", request["op"])
            }
        },
        None,
    )
    .0;
    assert!(matches!(
        tts.synthesize(&TtsRequest::new("hi").with_voice("nope")),
        Err(TtsError::Unsupported(_))
    ));

    let mut tts = tts_client(|_| Err(PlatformError::Timeout), None).0;
    assert_eq!(
        tts.synthesize(&TtsRequest::new("hi")),
        Err(TtsError::Timeout)
    );

    let mut tts = tts_client(|_| Err(PlatformError::Io("socket closed".into())), None).0;
    assert!(matches!(
        tts.synthesize(&TtsRequest::new("hi")),
        Err(TtsError::Unavailable(_))
    ));

    let mut tts = tts_client(|_| Ok("not json".into()), None).0;
    assert!(matches!(
        tts.synthesize(&TtsRequest::new("hi")),
        Err(TtsError::Protocol(_))
    ));

    let transport = FakeJsonlTransport::new(|_| {
        Ok(error_reply(
            &json!({"id": 1}),
            "auth_failed",
            "auth_failed: invalid",
        ))
    })
    .with_auth("expected");
    let client = MacosHelperClient::new(transport).with_auth("wrong");
    let mut tts = HelperTts::new(client);
    assert_eq!(
        tts.synthesize(&TtsRequest::new("hi")),
        Err(TtsError::AuthFailed)
    );

    let mut tts = tts_client(
        |request| {
            if request["op"] == "tts.speak" {
                Ok(error_reply(request, "failed", "failed: engine error"))
            } else {
                panic!("unexpected op {}", request["op"])
            }
        },
        None,
    )
    .0;
    assert!(matches!(
        tts.synthesize(&TtsRequest::new("hi")),
        Err(TtsError::Helper { code, .. }) if code == "failed"
    ));

    let (mut tts, sent) = tts_client(|request| Ok(error_reply(request, "denied", "denied")), None);
    let long_text = format!("secret {}", "x".repeat(2_100));
    let error = tts
        .synthesize(&TtsRequest::new(long_text.clone()))
        .unwrap_err();
    assert!(matches!(error, TtsError::TooLong { .. }));
    assert!(!error.to_string().contains("secret"));
    assert!(tts.synthesize(&TtsRequest::new("   ")).is_err());
    assert!(tts
        .synthesize(&TtsRequest::new("hi").with_voice("v".repeat(90)))
        .is_err());
    assert!(tts.stop_with_reason("nope", "immediate").is_err());
    assert!(sent.lock().unwrap().is_empty());
}

#[test]
fn helper_playback_bound_payloads_stop_mute_barge_in_and_poll_end() {
    let statuses = Arc::new(Mutex::new(VecDeque::from([
        json!({
            "muted": false,
            "playback": {
                "state": "idle",
                "muted": false,
                "queued_frames": 0,
                "last_end": {
                    "play_id": "play-1",
                    "audio_end_id": "audioend-1",
                    "reason": "completed",
                    "cancelled": false,
                    "frames": 2,
                    "samples": 960,
                    "sample_rate": RATE
                }
            }
        }),
        json!({
            "muted": false,
            "playback": {
                "state": "idle",
                "muted": false,
                "queued_frames": 0,
                "last_end": {
                    "play_id": "play-1",
                    "audio_end_id": "audioend-1",
                    "reason": "completed",
                    "cancelled": false,
                    "frames": 2,
                    "samples": 960,
                    "sample_rate": RATE
                }
            }
        }),
    ])));
    let script_statuses = Arc::clone(&statuses);
    let transport = FakeJsonlTransport::new(move |request| {
        let op = request["op"].as_str().unwrap_or_default();
        match op {
            "audio.play" => {
                let pcm = request["pcm"].as_str().unwrap();
                let bytes = b64_decode_len(pcm);
                Ok(ok_reply(
                    request,
                    json!({
                        "queued": true,
                        "play_id": "play-1",
                        "audio_end_id": "audioend-1",
                        "frames": 1,
                        "samples": bytes / 2,
                        "bytes": bytes,
                        "sample_rate": request["sample_rate"],
                        "frame_ms": request["frame_ms"],
                        "duration_ms": 20,
                        "state": "playing"
                    }),
                ))
            }
            "audio.stop" => Ok(ok_reply(
                request,
                json!({
                    "stopped": true,
                    "play_id": "play-1",
                    "audio_end_id": "audioend-1",
                    "flushed_frames": 1,
                    "flushed_samples": 480,
                    "reason": request["reason"],
                    "state": "idle",
                    "speech_stopped": false,
                    "speaking": false
                }),
            )),
            "audio.mute" => Ok(ok_reply(
                request,
                json!({
                    "muted": request["muted"],
                    "changed": true,
                    "playback_stopped": false,
                    "play_id": null,
                    "audio_end_id": null,
                    "flushed_frames": 0,
                    "flushed_samples": 0,
                    "speech_stopped": false,
                    "state": "idle",
                    "speaking": false
                }),
            )),
            "audio.barge_in" => Ok(ok_reply(
                request,
                json!({
                    "barge_in": true,
                    "stopped": true,
                    "play_id": "play-1",
                    "audio_end_id": "audioend-1",
                    "flushed_frames": 1,
                    "flushed_samples": 480,
                    "state": "idle",
                    "speech_stopped": true,
                    "speech_utterance_id": "speech-1",
                    "speech_audio_end_id": "system-1",
                    "speech_reason": "barge_in",
                    "speaking": false
                }),
            )),
            "audio.status" => {
                let mut queue = script_statuses.lock().unwrap();
                let payload = queue
                    .pop_front()
                    .unwrap_or_else(|| json!({"playback": {"state": "idle", "last_end": null}}));
                Ok(ok_reply(request, payload))
            }
            other => panic!("unexpected op {other}"),
        }
    });
    let sent = transport.sent_handle();
    let mut playback = HelperAudioPlayback::new(MacosHelperClient::new(transport));

    let samples = vec![321i16; FRAME_SAMPLES];
    let info = playback.play_pcm(&samples, RATE, 20).unwrap();
    assert_eq!(info.play_id, "play-1");
    assert_eq!(info.audio_end_id, "audioend-1");
    assert!(playback.is_active());
    let play_request = sent.lock().unwrap()[0].clone();
    assert_eq!(play_request["op"], "audio.play");
    assert_eq!(
        play_request["pcm"].as_str().unwrap(),
        b64_encode(&samples_to_bytes(&samples))
    );
    assert_eq!(play_request["sample_rate"], RATE);
    assert_eq!(play_request["frame_ms"], 20);

    let stopped = playback.stop(PlaybackStopReason::Interrupt).unwrap();
    assert!(stopped.stopped);
    assert!(!playback.is_active());
    let stop_request = sent.lock().unwrap()[1].clone();
    assert_eq!(stop_request["op"], "audio.stop");
    assert_eq!(stop_request["reason"], "interrupt");

    let muted = playback.mute(true).unwrap();
    assert!(muted.muted);
    assert!(playback.is_muted());
    let mute_request = sent.lock().unwrap()[2].clone();
    assert_eq!(mute_request["op"], "audio.mute");
    assert_eq!(mute_request["muted"], true);

    let barge = playback.barge_in().unwrap();
    assert!(barge.stopped);
    assert_eq!(barge.speech_utterance_id.as_deref(), Some("speech-1"));
    assert_eq!(sent.lock().unwrap()[3]["op"], "audio.barge_in");

    // Replay starts a fresh stream matching the scripted completion status.
    playback.play_pcm(&samples, RATE, 20).unwrap();
    let end = playback.poll_end().unwrap().expect("playback end");
    assert_eq!(end.play_id, "play-1");
    assert_eq!(end.audio_end_id, "audioend-1");
    assert!(!end.cancelled);
    assert_eq!(end.reason, "completed");
    assert_eq!(end.frames, 2);
    assert_eq!(end.samples, 960);
    assert_eq!(playback.poll_end().unwrap(), None);

    let before = sent.lock().unwrap().len();
    let oversized = vec![0i16; MAX_HELPER_PLAY_PCM_BYTES / 2 + 1];
    assert!(matches!(
        playback.play_pcm(&oversized, RATE, 20),
        Err(AudioError::PayloadTooLarge { .. })
    ));
    assert!(matches!(
        playback.play_pcm(&[], RATE, 20),
        Err(AudioError::InvalidArgs(_))
    ));
    assert!(matches!(
        playback.play_pcm(&[1, 2], 0, 20),
        Err(AudioError::InvalidArgs(_))
    ));
    assert!(matches!(
        playback.play_pcm(&[1, 2], RATE, 0),
        Err(AudioError::InvalidArgs(_))
    ));
    assert_eq!(sent.lock().unwrap().len(), before);
}

fn b64_decode_len(input: &str) -> usize {
    let trimmed = input.trim_end_matches('=');
    trimmed.len() * 6 / 8
}

#[test]
fn helper_jsonl_client_matches_reply_ids_and_surfaces_malformed_lines() {
    let status_line = json!({
        "id": 1,
        "ok": true,
        "permissions": {"microphone": "granted", "granted": true},
        "speech": {"speaking": false}
    })
    .to_string();
    let sent = Arc::new(Mutex::new(Vec::new()));
    let transport = QueueTransport {
        sent: Arc::clone(&sent),
        incoming: VecDeque::from([
            json!({"id": 99, "ok": true, "unrelated": true}).to_string(),
            status_line,
        ]),
        expected_auth: Some("match-token".into()),
    };
    let client = MacosHelperClient::new(transport).with_auth("match-token");
    let mut capture = HelperAudioCapture::new(client, HelperCaptureConfig::default());
    let status = capture.status().unwrap();
    assert_eq!(status.microphone.as_deref(), Some("granted"));
    assert_eq!(sent.lock().unwrap()[0]["op"], "audio.status");
    assert_eq!(sent.lock().unwrap()[0]["auth"], "match-token");

    let malformed = QueueTransport {
        sent: Arc::new(Mutex::new(Vec::new())),
        incoming: VecDeque::from(["not json".to_string()]),
        expected_auth: None,
    };
    let client = MacosHelperClient::new(malformed);
    let mut capture = HelperAudioCapture::new(client, HelperCaptureConfig::default());
    assert!(matches!(capture.status(), Err(AudioError::Protocol(_))));
}

#[test]
fn helper_capture_stop_flushes_and_drains_partial_tail() {
    let partial = frame_json(9, 500, RATE, 240);
    let transport = FakeJsonlTransport::new(move |request| match request["op"].as_str() {
        Some("audio.capture.start") => Ok(ok_reply(request, start_payload(RATE, 20, 64))),
        Some("audio.capture.stop") => Ok(ok_reply(
            request,
            json!({
                "stopped": true,
                "partial_samples_flushed": 240,
                "state": "idle",
                "active": false,
                "queued_frames": 1,
                "queued_samples": 240,
                "queued_bytes": 480
            }),
        )),
        Some("audio.capture.read") => {
            let frame = partial.clone();
            Ok(ok_reply(
                request,
                json!({
                    "frames": [frame],
                    "frame_count": 1,
                    "remaining_frames": 0,
                    "remaining_bytes": 0,
                    "active": false,
                    "state": "idle"
                }),
            ))
        }
        other => panic!("unexpected op {other:?}"),
    });
    let sent = transport.sent_handle();
    let client = MacosHelperClient::new(transport);
    let mut capture = HelperAudioCapture::new(client, HelperCaptureConfig::default());
    capture.start().unwrap();
    let (info, frames) = capture.stop_and_drain().unwrap();
    assert!(info.stopped);
    assert_eq!(info.partial_samples_flushed, 240);
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].seq, 9);
    assert_eq!(frames[0].samples.len(), 240);
    assert_eq!(frames[0].samples[0], 500);
    assert_eq!(
        sent_ops(&sent),
        vec![
            "audio.capture.start",
            "audio.capture.stop",
            "audio.capture.read"
        ]
    );
}
