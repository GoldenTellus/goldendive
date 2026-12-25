mod support;

use std::time::{Duration, Instant};

use gd_stt::{encode_wav, OpenAiCompatibleStt, Stt, SttConfig};
use support::{assert_contains, contains, Response, TestServer};

const RATE: u32 = 24_000;
const KEY: &str = "sk-test-secret-key-123";

fn config(server: &TestServer) -> SttConfig {
    SttConfig::new(server.base_url(), "whisper-1", KEY)
}

#[test]
fn posts_multipart_wav_and_parses_text() {
    let server = TestServer::spawn(|_| Response::json(200, r#"{"text":"  hello 世界 \n"}"#));
    let stt = OpenAiCompatibleStt::new(config(&server).with_language("zh")).unwrap();
    let samples = [3i16, -7, 1200, -3200];
    assert_eq!(stt.transcribe(&samples, RATE).unwrap(), "hello 世界");
    let request = server.finish();
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, "/v1/audio/transcriptions");
    let auth = format!("Bearer {KEY}");
    assert_eq!(request.header("authorization"), Some(auth.as_str()));
    assert_eq!(request.header("accept"), Some("application/json"));
    let content_type = request.header("content-type").expect("content-type");
    assert!(
        content_type.starts_with("multipart/form-data; boundary="),
        "unexpected content-type: {content_type}"
    );
    let body = request.body;
    assert_contains(&body, b"name=\"model\"\r\n\r\nwhisper-1\r\n");
    assert_contains(&body, b"name=\"language\"\r\n\r\nzh\r\n");
    assert_contains(
        &body,
        b"name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n",
    );
    assert_contains(&body, b"--\r\n");
    assert!(!contains(&body, b"response_format"));
    let wav = encode_wav(&samples, RATE, 1);
    assert_contains(&body, &wav);
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
}

#[test]
fn accepts_full_endpoint_with_trailing_slash() {
    let server = TestServer::spawn(|_| Response::json(200, r#"{"text":"ok"}"#));
    let endpoint = format!("{}/audio/transcriptions/", server.base_url());
    let stt = OpenAiCompatibleStt::new(SttConfig::new(endpoint, "gpt-4o-transcribe", KEY)).unwrap();
    assert_eq!(stt.transcribe(&[1i16, 2, 3], RATE).unwrap(), "ok");
    let request = server.finish();
    assert_eq!(request.path, "/v1/audio/transcriptions");
    assert!(!contains(&request.body, b"name=\"language\""));
}

#[test]
fn non_success_status_is_sanitized() {
    let server = TestServer::spawn(|_| {
        Response::json(
            401,
            format!("{{\"error\":\"invalid key {KEY}\\nretry later\"}}"),
        )
    });
    let stt = OpenAiCompatibleStt::new(config(&server)).unwrap();
    let err = stt.transcribe(&[1i16, 2, 3], RATE).unwrap_err();
    assert!(err.starts_with("stt request failed: HTTP 401"), "{err}");
    assert!(err.contains("[redacted]"), "{err}");
    assert!(!err.contains(KEY), "{err}");
    assert!(!err.contains('\n'), "{err}");
    server.finish();
}

#[test]
fn malformed_or_empty_json_is_rejected() {
    for body in [
        "not json".to_string(),
        r#"{"text":"   "}"#.to_string(),
        r#"{"text":42}"#.to_string(),
        r#"{"other":"x"}"#.to_string(),
    ] {
        let server = TestServer::spawn(move |_| Response::json(200, body.clone()));
        let stt = OpenAiCompatibleStt::new(config(&server)).unwrap();
        let err = stt.transcribe(&[1i16, 2], RATE).unwrap_err();
        assert!(err.starts_with("malformed stt response") || err.contains("empty transcript"));
        assert!(!err.contains(KEY), "{err}");
        server.finish();
    }
}

#[test]
fn oversized_response_is_bounded() {
    let body = format!("{{\"text\":\"{}\"}}", "a".repeat(500));
    let server = TestServer::spawn(move |_| Response::json(200, body));
    let stt = OpenAiCompatibleStt::new(config(&server).with_max_response_bytes(32)).unwrap();
    let err = stt.transcribe(&[1i16], RATE).unwrap_err();
    assert!(err.contains("exceeds"), "{err}");
    assert!(!err.contains(KEY), "{err}");
    server.finish();
}

#[test]
fn stalled_server_times_out() {
    let server = TestServer::spawn(|_| {
        Response::json(200, r#"{"text":"late"}"#).delayed(Duration::from_millis(400))
    });
    let stt = OpenAiCompatibleStt::new(config(&server).with_timeout_ms(60)).unwrap();
    let started = Instant::now();
    let err = stt.transcribe(&[1i16, 2, 3], RATE).unwrap_err();
    assert!(err.contains("timed out"), "{err}");
    assert!(
        started.elapsed() < Duration::from_millis(350),
        "timeout took {:?}",
        started.elapsed()
    );
    assert!(!err.contains(KEY), "{err}");
}
