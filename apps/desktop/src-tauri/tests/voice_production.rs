mod common;

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use common::FakeHelper;
use gd_live::VoiceRunnerState;
use gd_stt::{
    samples_to_bytes, GatingMode, HelperJsonlCall, HelperReply, OpenAiCompatibleStt, PlatformError,
    Stt, SttConfig,
};
use goldendive_desktop_lib::helper::SharedHelperAuth;
use goldendive_desktop_lib::voice::config::{provider_secret_values, EnvLookup};
use goldendive_desktop_lib::voice::engine::{build_pipeline, build_runner};
use goldendive_desktop_lib::voice::factory::{
    boxed_options, build_production_engine, resolve_helper_endpoint, ProductionOptions,
};
use goldendive_desktop_lib::voice::{VoiceEngine, VoiceStartRequest};
use serde_json::{json, Map, Value};

static NEXT: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("gd-voice-{}-{label}-{id}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn env_with(pairs: &[(&str, &str)]) -> EnvLookup {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    Arc::new(move |name| map.get(name).cloned())
}

fn write_config(dir: &Path, providers: Value, selected: Option<&str>) -> PathBuf {
    let mut doc = json!({ "providers": providers });
    if let Some(selected) = selected {
        doc["provider"] = json!(selected);
    }
    let path = dir.join("config.json");
    std::fs::write(&path, serde_json::to_string_pretty(&doc).unwrap()).expect("write config");
    path
}

fn provider(name: &str, base_url: &str, model: &str, env: Option<&str>) -> Value {
    let mut value = json!({"name": name, "base_url": base_url, "model": model});
    if let Some(env) = env {
        value["api_key_env"] = json!(env);
    }
    value
}

fn options(
    auth: SharedHelperAuth,
    config_path: Option<PathBuf>,
    env: EnvLookup,
    default_socket: Option<PathBuf>,
    env_token: Option<&str>,
) -> ProductionOptions {
    boxed_options(
        auth,
        config_path,
        env,
        default_socket,
        env_token.map(str::to_string),
    )
}

fn helper_auth(helper: &FakeHelper, token: &str) -> SharedHelperAuth {
    let auth = SharedHelperAuth::new();
    auth.set(helper.path(), token.to_string());
    auth
}

#[test]
fn helper_endpoint_prefers_shared_auth_and_falls_back_to_env() {
    let auth = SharedHelperAuth::new();
    let missing = resolve_helper_endpoint(&auth, None, None).unwrap_err();
    assert_eq!(
        (missing.status, missing.code.as_str()),
        (503, "helper_unavailable")
    );

    let (socket, token) = resolve_helper_endpoint(
        &auth,
        Some(PathBuf::from("/tmp/a.sock")),
        Some(" tok ".into()),
    )
    .expect("env fallback");
    assert_eq!(socket, PathBuf::from("/tmp/a.sock"));
    assert_eq!(token.as_deref(), Some("tok"));

    let (_, token) = resolve_helper_endpoint(
        &auth,
        Some(PathBuf::from("/tmp/a.sock")),
        Some("   ".into()),
    )
    .expect("blank token");
    assert!(token.is_none());

    auth.set(PathBuf::from("/tmp/b.sock"), "shared-token".into());
    let (socket, token) = resolve_helper_endpoint(
        &auth,
        Some(PathBuf::from("/tmp/a.sock")),
        Some("env-token".into()),
    )
    .expect("shared auth");
    assert_eq!(socket, PathBuf::from("/tmp/b.sock"));
    assert_eq!(token.as_deref(), Some("shared-token"));
}

#[test]
fn missing_or_insecure_helper_socket_is_503_helper_unavailable() {
    let dir = temp_dir("missing-helper");
    let missing_socket = dir.join("missing.sock");
    let opts = options(
        SharedHelperAuth::new(),
        Some(dir.join("config.json")),
        env_with(&[]),
        Some(missing_socket),
        Some("helper-env-token-secret"),
    );
    let error = build_production_engine(&opts, &VoiceStartRequest::default())
        .err()
        .expect("engine error");
    assert_eq!(
        (error.status, error.code.as_str()),
        (503, "helper_unavailable")
    );
    let json = serde_json::to_string(&error).unwrap();
    assert!(!json.contains("helper-env-token-secret"));
    let _ = std::fs::remove_dir_all(&dir);

    let helper = FakeHelper::start("insecure");
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(helper.path(), std::fs::Permissions::from_mode(0o666))
        .expect("chmod helper socket");
    let auth = helper_auth(&helper, "helper-token-value-secret");
    let opts = options(auth, None, env_with(&[]), None, None);
    let error = build_production_engine(&opts, &VoiceStartRequest::default())
        .err()
        .expect("engine error");
    assert_eq!(
        (error.status, error.code.as_str()),
        (503, "helper_unavailable")
    );
    let json = serde_json::to_string(&error).unwrap();
    assert!(!json.contains("helper-token-value-secret"));
}

#[test]
fn missing_config_is_provider_not_configured_without_network() {
    let helper = FakeHelper::start("missing-config");
    let auth = helper_auth(&helper, "helper-token-value-secret");
    let dir = temp_dir("missing-config");
    let opts = options(
        auth,
        Some(dir.join("config.json")),
        env_with(&[]),
        None,
        None,
    );
    let error = build_production_engine(&opts, &VoiceStartRequest::default())
        .err()
        .expect("engine error");
    assert_eq!(
        (error.status, error.code.as_str()),
        (503, "provider_not_configured")
    );
    let json = serde_json::to_string(&error).unwrap();
    assert!(!json.contains("helper-token-value-secret"));
    assert_eq!(helper.ops(), vec!["health"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_key_and_incomplete_provider_are_structured() {
    let helper = FakeHelper::start("missing-key");
    let auth = helper_auth(&helper, "helper-token");
    let dir = temp_dir("missing-key");
    let path = write_config(
        &dir,
        json!([provider(
            "openai",
            "https://api.example.com/v1",
            "whisper-1",
            Some("GD_VOICE_TEST_MISSING_KEY")
        )]),
        Some("openai"),
    );
    let opts = options(auth.clone(), Some(path), env_with(&[]), None, None);
    let error = build_production_engine(&opts, &VoiceStartRequest::default())
        .err()
        .expect("engine error");
    assert_eq!(
        (error.status, error.code.as_str()),
        (503, "stt_key_missing")
    );
    assert!(error.message.contains("GD_VOICE_TEST_MISSING_KEY"));

    let path = write_config(
        &dir,
        json!([provider(
            "openai",
            "https://api.example.com/v1",
            "whisper-1",
            None
        )]),
        None,
    );
    let opts = options(auth, Some(path), env_with(&[]), None, None);
    let error = build_production_engine(&opts, &VoiceStartRequest::default())
        .err()
        .expect("engine error");
    assert_eq!(
        (error.status, error.code.as_str()),
        (503, "provider_not_configured")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_endpoint_is_stt_unavailable_and_key_is_redacted() {
    const KEY: &str = "sk-voice-prod-secret-456";
    let helper = FakeHelper::start("bad-endpoint");
    let auth = helper_auth(&helper, "helper-token");
    let dir = temp_dir("bad-endpoint");
    let path = write_config(
        &dir,
        json!([provider(
            "openai",
            "http://api.example.com/v1",
            "whisper-1",
            Some("GD_VOICE_TEST_KEY")
        )]),
        Some("openai"),
    );
    let opts = options(
        auth,
        Some(path),
        env_with(&[("GD_VOICE_TEST_KEY", KEY)]),
        None,
        None,
    );
    let error = build_production_engine(&opts, &VoiceStartRequest::default())
        .err()
        .expect("engine error");
    assert_eq!(
        (error.status, error.code.as_str()),
        (503, "stt_unavailable")
    );
    let json = serde_json::to_string(&error).unwrap();
    assert!(!json.contains(KEY));
    assert!(!error.message.contains(KEY));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn valid_config_builds_idle_engine_and_secret_values() {
    const KEY: &str = "sk-valid-key-123456";
    let helper = FakeHelper::start("valid-config");
    let auth = helper_auth(&helper, "helper-token");
    let dir = temp_dir("valid-config");
    let path = write_config(
        &dir,
        json!([provider(
            "openai",
            "https://api.example.com/v1",
            "whisper-1",
            Some("GD_VOICE_TEST_KEY")
        )]),
        Some("openai"),
    );
    let env = env_with(&[("GD_VOICE_TEST_KEY", KEY)]);
    assert_eq!(provider_secret_values(&path, &env), vec![KEY.to_string()]);
    let opts = options(auth, Some(path), env, None, None);
    let mut engine = build_production_engine(&opts, &VoiceStartRequest::default()).expect("engine");
    assert_eq!(engine.state(), VoiceRunnerState::Idle);
    assert!(engine.helper_available());
    assert!(!engine.is_muted());
    assert!(engine.take_pending_turns().is_empty());
    drop(engine);
    drop(helper);
    let _ = std::fs::remove_dir_all(&dir);
}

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

const RATE: u32 = 24_000;
const FRAME_SAMPLES: usize = 480;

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

struct FakeCallState {
    requests: Vec<(String, Value)>,
    read_script: VecDeque<Value>,
}

struct FakeCall {
    state: Arc<Mutex<FakeCallState>>,
    next_id: u64,
}

impl FakeCall {
    fn new() -> (Self, Arc<Mutex<FakeCallState>>) {
        let state = Arc::new(Mutex::new(FakeCallState {
            requests: Vec::new(),
            read_script: VecDeque::new(),
        }));
        (
            Self {
                state: state.clone(),
                next_id: 1,
            },
            state,
        )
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
        let mut state = self.state.lock().expect("call state lock");
        state
            .requests
            .push((op.to_string(), Value::Object(args.clone())));
        let payload = match op {
            "audio.capture.start" => {
                let rate = args
                    .get("sample_rate")
                    .and_then(Value::as_u64)
                    .unwrap_or(24_000);
                let frame_ms = args.get("frame_ms").and_then(Value::as_u64).unwrap_or(20);
                json!({
                    "capture": true,
                    "permission": "granted",
                    "state": "running",
                    "active": true,
                    "sample_rate": rate,
                    "frame_ms": frame_ms,
                    "frame_samples": rate * frame_ms / 1000,
                    "max_queue_frames": args.get("max_queue_frames").cloned().unwrap_or(json!(64)),
                    "queued_frames": 0
                })
            }
            "audio.capture.read" => state
                .read_script
                .pop_front()
                .unwrap_or_else(|| read_reply(Vec::new())),
            "audio.capture.stop" => json!({
                "stopped": true,
                "partial_samples_flushed": 0,
                "state": "idle",
                "active": false,
                "queued_frames": 0,
                "queued_samples": 0,
                "queued_bytes": 0
            }),
            "audio.capture.cancel" => json!({
                "cancelled": true,
                "was_active": true,
                "discarded_frames": 0,
                "discarded_samples": 0,
                "discarded_bytes": 0,
                "partial_samples_discarded": 0,
                "state": "idle",
                "active": false
            }),
            "tts.speak" => json!({
                "speech_fallback": true,
                "utterance_id": "speech-0",
                "audio_end_id": "system-0",
                "speaking": true
            }),
            "tts.stop" => json!({
                "stopped": true,
                "utterance_id": "speech-0",
                "audio_end_id": "system-0",
                "reason": args.get("reason").cloned().unwrap_or(json!("stop")),
                "boundary": args.get("boundary").cloned().unwrap_or(json!("immediate")),
                "speaking": false,
                "speech_fallback": true
            }),
            "audio.status" => json!({
                "permissions": {"microphone": "granted", "granted": true},
                "muted": false,
                "capture": {"state": "running", "active": true, "sample_rate": RATE, "frame_ms": 20, "frame_samples": FRAME_SAMPLES},
                "playback": {"state": "idle", "muted": false, "queued_frames": 0, "last_end": null},
                "speech": {"speaking": false, "last_event": null, "last_audio_end_id": null}
            }),
            "audio.barge_in" => json!({"barge_in": true, "stopped": false, "speaking": false}),
            "audio.mute" => {
                json!({"muted": args.get("muted").cloned().unwrap_or(json!(false)), "changed": true})
            }
            "audio.play" => {
                json!({"queued": true, "play_id": "play-0", "audio_end_id": "audioend-0", "frames": 1, "samples": 480, "bytes": 960, "state": "playing"})
            }
            "audio.stop" => json!({"stopped": true, "reason": "stop", "state": "idle"}),
            other => {
                let mut error = Map::new();
                error.insert("code".into(), json!("unsupported"));
                error.insert("error".into(), json!(format!("unsupported: {other}")));
                return Ok(HelperReply {
                    id,
                    ok: false,
                    code: Some("unsupported".into()),
                    error: Some(format!("unsupported: {other}")),
                    payload: error,
                });
            }
        };
        let mut map = payload.as_object().cloned().unwrap_or_default();
        map.insert("id".into(), json!(id));
        map.insert("ok".into(), json!(true));
        Ok(HelperReply {
            id,
            ok: true,
            code: None,
            error: None,
            payload: map,
        })
    }
}

struct CountingStt {
    calls: Arc<Mutex<Vec<(usize, u32)>>>,
}

impl Stt for CountingStt {
    fn transcribe(&self, samples: &[i16], sample_rate_hz: u32) -> Result<String, String> {
        self.calls
            .lock()
            .expect("stt calls lock")
            .push((samples.len(), sample_rate_hz));
        Ok("cloud transcript".into())
    }
}

fn utterance_script() -> VecDeque<Value> {
    let loud: Vec<Value> = (0..8).map(|seq| frame_json(seq, 10_000)).collect();
    let quiet: Vec<Value> = (8..11).map(|seq| frame_json(seq, 0)).collect();
    VecDeque::from([
        read_reply(loud),
        read_reply(Vec::new()),
        read_reply(quiet),
        read_reply(Vec::new()),
    ])
}

#[test]
fn batch_stt_asr_and_runner_wire_helper_capture_tts_and_stt_on_finish() {
    let (call, state) = FakeCall::new();
    state.lock().expect("call state lock").read_script = utterance_script();
    let stt_calls = Arc::new(Mutex::new(Vec::new()));
    let pipeline = build_pipeline(
        CountingStt {
            calls: stt_calls.clone(),
        },
        GatingMode::Continuous,
    )
    .expect("pipeline");
    let validated = VoiceStartRequest {
        mode: Some("continuous".into()),
        ..Default::default()
    }
    .validate()
    .expect("validate");
    let mut engine: Box<dyn VoiceEngine> =
        Box::new(build_runner(call, pipeline, &validated).expect("runner"));

    let started = engine.start();
    assert!(started
        .iter()
        .any(|event| matches!(event, gd_live::VoiceRunnerEvent::Started)));
    // The fake call also needs to be observable through the shared state.
    let requests = state.lock().expect("call state lock").requests.clone();
    assert_eq!(requests[0].0, "audio.capture.start");
    assert_eq!(requests[0].1["sample_rate"], RATE);
    assert_eq!(requests[0].1["frame_ms"], 20);
    assert_eq!(requests[0].1["max_queue_frames"], 64);
    assert!(stt_calls.lock().expect("stt calls lock").is_empty());

    // First poll processes loud speech but the utterance is not finished yet.
    let first = engine.poll();
    assert!(!first.iter().any(|event| matches!(
        event,
        gd_live::VoiceRunnerEvent::Bridge(gd_live::VoiceBridgeEvent::TranscriptFinal { .. })
    )));
    assert!(stt_calls.lock().expect("stt calls lock").is_empty());
    assert!(engine.take_pending_turns().is_empty());

    // Second poll delivers the hangover silence -> utterance ends -> STT runs once.
    let second = engine.poll();
    let calls = stt_calls.lock().expect("stt calls lock").clone();
    assert_eq!(calls.len(), 1, "STT must only run on utterance finish");
    assert_eq!(calls[0].1, RATE);
    assert!(calls[0].0 >= 8 * FRAME_SAMPLES);
    assert!(second.iter().any(|event| matches!(
        event,
        gd_live::VoiceRunnerEvent::Bridge(gd_live::VoiceBridgeEvent::TranscriptFinal {
            text,
            source: gd_live::TranscriptSource::LocalAsr,
            ..
        }) if text == "cloud transcript"
    )));
    let turns = engine.take_pending_turns();
    assert_eq!(turns.len(), 1);
    assert_eq!(turns[0].text, "cloud transcript");

    // Helper AVSpeech TTS path: tts.speak carries the text and emits audio_end_id.
    let spoken = engine.speak("hello world");
    let speak_request = state
        .lock()
        .expect("call state lock")
        .requests
        .iter()
        .rev()
        .find(|(op, _)| op == "tts.speak")
        .cloned()
        .expect("tts.speak");
    assert_eq!(speak_request.1["text"], "hello world");
    assert!(spoken.iter().any(|event| matches!(
        event,
        gd_live::VoiceRunnerEvent::Bridge(gd_live::VoiceBridgeEvent::AudioOut {
            audio_end_id: Some(id),
            speech_fallback: true,
            final_chunk: true,
            ..
        }) if id == "system-0"
    )));
    assert_eq!(stt_calls.lock().expect("stt calls lock").len(), 1);

    // Stop flushes capture and stops helper speech; cancel maps to capture cancel/barge-in.
    let stopped = engine.stop();
    assert!(stopped
        .iter()
        .any(|event| matches!(event, gd_live::VoiceRunnerEvent::Stopped)));
    let ops = state
        .lock()
        .expect("call state lock")
        .requests
        .iter()
        .map(|(op, _)| op.clone())
        .collect::<Vec<_>>();
    assert!(ops.contains(&"audio.capture.stop".to_string()));
    assert!(ops.contains(&"tts.stop".to_string()));

    let restarted = engine.start();
    assert!(restarted
        .iter()
        .any(|event| matches!(event, gd_live::VoiceRunnerEvent::Started)));
    let cancelled = engine.cancel();
    assert!(cancelled
        .iter()
        .any(|event| matches!(event, gd_live::VoiceRunnerEvent::Stopped)));
    let ops = state
        .lock()
        .expect("call state lock")
        .requests
        .iter()
        .map(|(op, _)| op.clone())
        .collect::<Vec<_>>();
    assert!(ops.contains(&"audio.capture.cancel".to_string()));
    assert!(ops.contains(&"audio.barge_in".to_string()));
}

#[test]
fn openai_compatible_stt_is_invoked_only_at_utterance_finish() {
    // Loopback endpoint port 1 is refused immediately; no external network is used.
    let stt_config =
        SttConfig::new("http://127.0.0.1:1/v1", "whisper-1", "sk-test-key").with_timeout_ms(500);
    let stt = OpenAiCompatibleStt::new(stt_config).expect("stt adapter");
    let pipeline = build_pipeline(stt, GatingMode::Continuous).expect("pipeline");
    let validated = VoiceStartRequest::default().validate().expect("validate");
    let (call, state) = FakeCall::new();
    state.lock().expect("call state lock").read_script = utterance_script();
    let mut engine: Box<dyn VoiceEngine> =
        Box::new(build_runner(call, pipeline, &validated).expect("runner"));
    engine.start();

    let first = engine.poll();
    assert!(!first.iter().any(|event| matches!(
        event,
        gd_live::VoiceRunnerEvent::Bridge(gd_live::VoiceBridgeEvent::Error { stage, .. })
            if *stage == "asr"
    )));

    let second = engine.poll();
    let asr_error = second.iter().find_map(|event| match event {
        gd_live::VoiceRunnerEvent::Bridge(gd_live::VoiceBridgeEvent::Error { stage, message })
            if *stage == "asr" =>
        {
            Some(message.clone())
        }
        _ => None,
    });
    let message = asr_error.expect("ASR error after utterance finish");
    assert!(message.contains("stt request failed"), "{message}");
    assert!(!message.contains("sk-test-key"), "{message}");
}
