use std::sync::{Arc, Mutex};

use gd_mcp::control_plane::{handle_control_request, ControlPlane};
use gd_mcp::voice_control::{VoicePreview, VoiceTtsBackend};
use gd_stt::{SpeechVoice, SpeechVoiceList, TtsError};
use serde_json::{json, Value};

#[derive(Default)]
struct FakeTts {
    voices: Vec<SpeechVoice>,
    voice_calls: Vec<(Option<String>, u32)>,
    voice_error: Option<TtsError>,
    preview_calls: Vec<(String, Option<String>)>,
    preview_error: Option<TtsError>,
}

impl VoiceTtsBackend for FakeTts {
    fn voices(&mut self, language: Option<&str>, limit: u32) -> Result<SpeechVoiceList, TtsError> {
        self.voice_calls.push((language.map(str::to_string), limit));
        if let Some(error) = self.voice_error.take() {
            return Err(error);
        }
        let voices = self.voices.clone();
        Ok(SpeechVoiceList {
            count: voices.len(),
            total: voices.len(),
            limit: limit as usize,
            voices,
        })
    }

    fn preview(&mut self, text: &str, voice: Option<&str>) -> Result<VoicePreview, TtsError> {
        self.preview_calls
            .push((text.to_string(), voice.map(str::to_string)));
        if let Some(error) = self.preview_error.take() {
            return Err(error);
        }
        if text.trim().is_empty() {
            return Err(TtsError::EmptyText);
        }
        Ok(VoicePreview {
            audio_end_id: "audio-end-1".into(),
            utterance_id: Some("utt-1".into()),
            speech_fallback: true,
            chars: text.chars().count(),
        })
    }
}

fn sample_voice() -> SpeechVoice {
    SpeechVoice {
        id: "com.apple.voice.compact.zh-CN.Tingting".into(),
        name: "Tingting".into(),
        language: "zh-CN".into(),
        quality: "default".into(),
    }
}

fn setup(fake: FakeTts) -> (ControlPlane, Arc<Mutex<FakeTts>>) {
    let fake = Arc::new(Mutex::new(fake));
    let trait_tts: Arc<Mutex<dyn VoiceTtsBackend>> = fake.clone();
    (ControlPlane::default().with_voice_tts(trait_tts), fake)
}

fn json_headers() -> Vec<(String, String)> {
    vec![("Content-Type".into(), "application/json".into())]
}

fn send(plane: &ControlPlane, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
    let bytes = body
        .map(|value| value.to_string().into_bytes())
        .unwrap_or_default();
    let headers = if bytes.is_empty() {
        Vec::new()
    } else {
        json_headers()
    };
    let response = handle_control_request(plane, method, path, &headers, &bytes);
    let value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
    (response.status, value)
}

fn post(plane: &ControlPlane, path: &str, body: Value) -> (u16, Value) {
    send(plane, "POST", path, Some(body))
}

#[test]
fn voice_routes_unwired_and_wrong_methods_are_honest() {
    let plane = ControlPlane::default();
    let (status, body) = send(&plane, "GET", "/agent/voice", None);
    assert_eq!(status, 503);
    assert_eq!(body["error"]["code"], "helper_unavailable");
    let (status, body) = post(&plane, "/agent/voice/preview", json!({"text": "hello"}));
    assert_eq!(status, 503);
    assert_eq!(body["error"]["code"], "helper_unavailable");

    let response = handle_control_request(&plane, "POST", "/agent/voice", &json_headers(), b"{}");
    assert_eq!(response.status, 405);
    assert_eq!(response.header("allow"), Some("GET"));
    let response = handle_control_request(&plane, "GET", "/agent/voice/preview", &[], b"");
    assert_eq!(response.status, 405);
    assert_eq!(response.header("allow"), Some("POST"));
    let (status, _) = send(&plane, "GET", "/agent/voice/unknown", None);
    assert_eq!(status, 501);
}

#[test]
fn voice_list_returns_helper_voices_and_validates_query() {
    let (plane, fake) = setup(FakeTts {
        voices: vec![sample_voice()],
        ..FakeTts::default()
    });
    let (status, body) = send(&plane, "GET", "/agent/voice", None);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["backend"], "helper");
    assert_eq!(body["count"], 1);
    assert_eq!(body["total"], 1);
    assert_eq!(body["limit"], 100);
    assert_eq!(
        body["voices"][0]["id"],
        "com.apple.voice.compact.zh-CN.Tingting"
    );
    assert_eq!(body["voices"][0]["name"], "Tingting");
    assert_eq!(body["voices"][0]["language"], "zh-CN");
    assert_eq!(body["voices"][0]["quality"], "default");
    let calls = fake.lock().unwrap().voice_calls.clone();
    assert_eq!(calls, vec![(None, 100)]);

    let (status, body) = send(&plane, "GET", "/agent/voice?language=zh-CN&limit=25", None);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["limit"], 25);
    assert_eq!(
        fake.lock().unwrap().voice_calls.last().unwrap(),
        &(Some("zh-CN".to_string()), 25)
    );

    for path in [
        "/agent/voice?limit=0",
        "/agent/voice?limit=201",
        "/agent/voice?limit=abc",
        "/agent/voice?other=1",
        "/agent/voice?language=bad!",
        "/agent/voice?language=",
    ] {
        let (status, body) = send(&plane, "GET", path, None);
        assert_eq!(status, 400, "{path}: {body}");
        assert_eq!(body["error"]["code"], "invalid_args", "{path}");
    }

    for (error, expected_status, expected_code) in [
        (TtsError::AuthFailed, 503, "helper_auth_failed"),
        (TtsError::PermissionDenied, 503, "helper_permission"),
        (TtsError::Timeout, 503, "helper_timeout"),
        (
            TtsError::Unavailable("helper down".into()),
            503,
            "helper_unavailable",
        ),
    ] {
        let (plane, _) = setup(FakeTts {
            voice_error: Some(error),
            ..FakeTts::default()
        });
        let (status, body) = send(&plane, "GET", "/agent/voice", None);
        assert_eq!(status, expected_status);
        assert_eq!(body["error"]["code"], expected_code);
    }
}

#[test]
fn voice_preview_validates_body_maps_errors_and_does_not_echo_text() {
    let (plane, fake) = setup(FakeTts::default());
    let (status, body) = post(
        &plane,
        "/agent/voice/preview",
        json!({"text": "你好世界", "voice": "zh-CN-Tingting"}),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["ok"], true);
    assert_eq!(body["audio_end_id"], "audio-end-1");
    assert_eq!(body["utterance_id"], "utt-1");
    assert_eq!(body["speech_fallback"], true);
    assert_eq!(body["chars"], 4);
    assert!(!body.to_string().contains("你好世界"));
    assert!(!body.to_string().contains("zh-CN-Tingting"));
    assert_eq!(
        fake.lock().unwrap().preview_calls,
        vec![("你好世界".to_string(), Some("zh-CN-Tingting".to_string()))]
    );

    let response = handle_control_request(&plane, "POST", "/agent/voice/preview", &[], b"{}");
    assert_eq!(response.status, 415);
    let response = handle_control_request(
        &plane,
        "POST",
        "/agent/voice/preview",
        &json_headers(),
        b"{bad",
    );
    assert_eq!(response.status, 400);

    for (body_value, expected_status) in [
        (json!({}), 400),
        (json!({"text": ""}), 400),
        (json!({"text": "   "}), 400),
        (json!({"text": 5}), 400),
        (json!({"text": "ok", "voice": 5}), 400),
        (json!({"text": "ok", "voice": ""}), 400),
        (json!({"text": "ok", "extra": true}), 400),
    ] {
        let (status, body) = post(&plane, "/agent/voice/preview", body_value.clone());
        assert_eq!(status, expected_status, "{body_value}: {body}");
        assert_eq!(body["error"]["code"], "invalid_args");
    }

    let long_text = "a".repeat(8193);
    let (status, body) = post(&plane, "/agent/voice/preview", json!({"text": long_text}));
    assert_eq!(status, 400);
    assert_eq!(body["error"]["code"], "invalid_args");

    for (error, expected_status, expected_code) in [
        (TtsError::PermissionDenied, 503, "helper_permission"),
        (TtsError::Denied, 403, "tts_denied"),
        (TtsError::Busy, 409, "voice_busy"),
        (
            TtsError::TooLong {
                chars: 900,
                max: 500,
            },
            400,
            "invalid_args",
        ),
        (
            TtsError::Helper {
                code: "screen_locked".into(),
                message: "locked".into(),
            },
            503,
            "helper_error",
        ),
    ] {
        let (plane, _) = setup(FakeTts {
            preview_error: Some(error),
            ..FakeTts::default()
        });
        let (status, body) = post(
            &plane,
            "/agent/voice/preview",
            json!({"text": "secret text"}),
        );
        assert_eq!(status, expected_status);
        assert_eq!(body["error"]["code"], expected_code);
        assert!(!body.to_string().contains("secret text"));
    }
}
