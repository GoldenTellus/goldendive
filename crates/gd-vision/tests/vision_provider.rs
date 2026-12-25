mod common;

use std::time::{Duration, Instant};

use common::{RawResponse, TestServer};
use gd_vision::{
    AnthropicVision, AskOptions, FallbackVision, OpenAiCompatibleVision, VisionError,
    VisionProvider, MAX_IMAGE_BYTES, MAX_PROMPT_CHARS,
};
use serde_json::json;

const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];

struct ScriptedVision {
    name: &'static str,
    result: Result<String, VisionError>,
}

impl VisionProvider for ScriptedVision {
    fn ask(&self, _image: &[u8], _prompt: &str, _opts: &AskOptions) -> Result<String, VisionError> {
        self.result.clone()
    }

    fn name(&self) -> &str {
        self.name
    }
}

fn scripted(name: &'static str, result: Result<String, VisionError>) -> Box<dyn VisionProvider> {
    Box::new(ScriptedVision { name, result })
}

#[test]
fn openai_request_shape_auth_system_and_string_response() {
    let server = TestServer::spawn(RawResponse::json(&json!({
        "choices": [{"message": {"content": "a red button"}}]
    })));
    let provider = OpenAiCompatibleVision::new(server.url("/v1"), "gpt-4o-mini", "sk-secret");
    let opts = AskOptions {
        system: Some("be brief".into()),
        max_tokens: 256,
    };
    let answer = provider.ask(PNG, "what is on screen?", &opts).unwrap();
    assert_eq!(answer, "a red button");
    assert_eq!(provider.name(), "openai-compatible");

    let request = server.take_request();
    assert_eq!(request.request_line, "POST /v1/chat/completions HTTP/1.1");
    assert_eq!(request.header("authorization"), Some("Bearer sk-secret"));
    assert_eq!(request.header("content-type"), Some("application/json"));
    assert_eq!(request.header("accept"), Some("application/json"));
    let body = request.json();
    assert_eq!(body["model"], "gpt-4o-mini");
    assert_eq!(body["max_tokens"], 256);
    assert_eq!(body["messages"][0]["role"], "system");
    assert_eq!(body["messages"][0]["content"], "be brief");
    assert_eq!(body["messages"][1]["role"], "user");
    assert_eq!(
        body["messages"][1]["content"][0],
        json!({"type": "text", "text": "what is on screen?"})
    );
    assert_eq!(
        body["messages"][1]["content"][1]["image_url"]["url"],
        "data:image/png;base64,iVBORw0KGgo="
    );
}

#[test]
fn openai_full_endpoint_jpeg_and_array_response() {
    let server = TestServer::spawn(RawResponse::json(&json!({
        "choices": [{"message": {"content": [
            {"type": "text", "text": "looks "},
            {"type": "text", "text": "good"}
        ]}}]
    })));
    let provider =
        OpenAiCompatibleVision::new(server.url("/v1/chat/completions"), "gpt-test", "sk-test");
    let answer = provider
        .ask(JPEG, "describe", &AskOptions::default())
        .unwrap();
    assert_eq!(answer, "looks good");
    let request = server.take_request();
    assert_eq!(request.request_line, "POST /v1/chat/completions HTTP/1.1");
    let body = request.json();
    assert_eq!(body["max_tokens"], 512);
    assert_eq!(body["messages"].as_array().unwrap().len(), 1);
    assert_eq!(
        body["messages"][0]["content"][1]["image_url"]["url"],
        "data:image/jpeg;base64,/9j/4AAQ"
    );
}

#[test]
fn anthropic_request_headers_json_and_text_parts() {
    let server = TestServer::spawn(RawResponse::json(&json!({
        "content": [
            {"type": "thinking", "thinking": "internal"},
            {"type": "text", "text": "hello "},
            {"type": "text", "text": "world"}
        ]
    })));
    let provider = AnthropicVision {
        endpoint: server.url("/v1/messages"),
        model: "claude-test".into(),
        api_key: "ant-secret".into(),
        ..Default::default()
    };
    let opts = AskOptions {
        system: Some("be terse".into()),
        max_tokens: 1024,
    };
    let answer = provider.ask(PNG, "what is this?", &opts).unwrap();
    assert_eq!(answer, "hello world");
    assert_eq!(provider.name(), "anthropic");

    let request = server.take_request();
    assert_eq!(request.request_line, "POST /v1/messages HTTP/1.1");
    assert_eq!(request.header("x-api-key"), Some("ant-secret"));
    assert_eq!(request.header("anthropic-version"), Some("2023-06-01"));
    assert_eq!(request.header("content-type"), Some("application/json"));
    assert_eq!(request.header("accept"), Some("application/json"));
    assert_eq!(request.header("authorization"), None);
    let body = request.json();
    assert_eq!(body["model"], "claude-test");
    assert_eq!(body["max_tokens"], 1024);
    assert_eq!(body["system"], "be terse");
    assert_eq!(body["messages"][0]["role"], "user");
    assert_eq!(
        body["messages"][0]["content"][0],
        json!({"type": "text", "text": "what is this?"})
    );
    assert_eq!(
        body["messages"][0]["content"][1],
        json!({
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": "image/png",
                "data": "iVBORw0KGgo="
            }
        })
    );
}

#[test]
fn http_error_status_is_bounded_and_redacts_key() {
    let body = format!("bad key sk-secret {}", "x".repeat(1000));
    let server = TestServer::spawn(RawResponse::status(401, body));
    let provider = OpenAiCompatibleVision::new(server.url("/v1"), "m", "sk-secret");
    let err = provider.ask(PNG, "hi", &AskOptions::default()).unwrap_err();
    assert_eq!(err.code, "http_status");
    assert!(err.message.contains("401"));
    assert!(err.message.contains("[redacted]"));
    assert!(!err.message.contains("sk-secret"));
    assert!(err.message.chars().count() < 300);
}

#[test]
fn malformed_and_empty_responses_are_rejected() {
    let malformed = TestServer::spawn(RawResponse::ok("not json"));
    let provider = OpenAiCompatibleVision::new(malformed.url("/v1"), "m", "sk-test");
    let err = provider.ask(PNG, "hi", &AskOptions::default()).unwrap_err();
    assert_eq!(err.code, "invalid_response");

    let empty = TestServer::spawn(RawResponse::json(&json!({
        "choices": [{"message": {"content": ""}}]
    })));
    let provider = OpenAiCompatibleVision::new(empty.url("/v1"), "m", "sk-test");
    let err = provider.ask(PNG, "hi", &AskOptions::default()).unwrap_err();
    assert_eq!(err.code, "empty_response");

    let anthropic_empty = TestServer::spawn(RawResponse::json(&json!({"content": []})));
    let provider = AnthropicVision::new("claude", "ant-test")
        .with_endpoint(anthropic_empty.url("/v1/messages"));
    let err = provider.ask(PNG, "hi", &AskOptions::default()).unwrap_err();
    assert_eq!(err.code, "empty_response");
}

#[test]
fn image_and_prompt_validation_happens_before_network() {
    let provider = OpenAiCompatibleVision::new("https://api.openai.com/v1", "m", "sk-test");
    let opts = AskOptions::default();
    assert_eq!(
        provider.ask(&[], "hi", &opts).unwrap_err().code,
        "invalid_image"
    );
    assert_eq!(
        provider.ask(b"GIF89a", "hi", &opts).unwrap_err().code,
        "unsupported_image"
    );
    let mut oversized = vec![0u8; MAX_IMAGE_BYTES + 1];
    oversized[..PNG.len()].copy_from_slice(PNG);
    assert_eq!(
        provider.ask(&oversized, "hi", &opts).unwrap_err().code,
        "image_too_large"
    );
    assert_eq!(
        provider.ask(PNG, "  ", &opts).unwrap_err().code,
        "invalid_prompt"
    );
    let long_prompt = "p".repeat(MAX_PROMPT_CHARS + 1);
    assert_eq!(
        provider.ask(PNG, &long_prompt, &opts).unwrap_err().code,
        "prompt_too_long"
    );
}

#[test]
fn non_loopback_http_endpoint_is_rejected() {
    let provider = OpenAiCompatibleVision::new("http://example.com/v1", "m", "sk-test");
    let err = provider.ask(PNG, "hi", &AskOptions::default()).unwrap_err();
    assert_eq!(err.code, "invalid_endpoint");
    assert!(err.message.contains("loopback"));
    let anthropic =
        AnthropicVision::new("claude", "ant-test").with_endpoint("http://example.com/v1/messages");
    let err = anthropic
        .ask(PNG, "hi", &AskOptions::default())
        .unwrap_err();
    assert_eq!(err.code, "invalid_endpoint");
}

#[test]
fn timeout_is_enforced_against_stalling_server() {
    let server = TestServer::spawn(
        RawResponse::json(&json!({"choices": [{"message": {"content": "late"}}]}))
            .delayed(Duration::from_millis(300)),
    );
    let provider =
        OpenAiCompatibleVision::new(server.url("/v1"), "m", "sk-secret").with_timeout_ms(100);
    let started = Instant::now();
    let err = provider.ask(PNG, "hi", &AskOptions::default()).unwrap_err();
    let elapsed = started.elapsed();
    assert_eq!(err.code, "timeout");
    assert!(elapsed < Duration::from_secs(1), "elapsed {elapsed:?}");
    assert!(!err.message.contains("sk-secret"));
}

#[test]
fn response_size_cap_is_enforced() {
    let response = json!({"choices": [{"message": {"content": "x".repeat(256)}}]});
    let server = TestServer::spawn(RawResponse::json(&response));
    let provider =
        OpenAiCompatibleVision::new(server.url("/v1"), "m", "sk-test").with_max_response_bytes(64);
    let err = provider.ask(PNG, "hi", &AskOptions::default()).unwrap_err();
    assert_eq!(err.code, "response_too_large");
}

#[test]
fn debug_output_redacts_api_keys() {
    let openai = OpenAiCompatibleVision::new("https://api.openai.com/v1", "m", "sk-secret");
    let anthropic = AnthropicVision::new("claude", "ant-secret");
    let debug = format!("{openai:?} {anthropic:?}");
    assert!(debug.contains("[redacted]"));
    assert!(!debug.contains("sk-secret"));
    assert!(!debug.contains("ant-secret"));
}

#[test]
fn fallback_uses_next_provider_after_failure() {
    let fallback = FallbackVision::new(vec![
        scripted("primary", Err(VisionError::new("http_status", "HTTP 503"))),
        scripted("backup", Ok("from backup".into())),
    ]);
    assert_eq!(fallback.name(), "fallback");
    assert_eq!(
        fallback.ask(PNG, "hi", &AskOptions::default()).unwrap(),
        "from backup"
    );
}

#[test]
fn fallback_aggregates_all_failures_with_names_and_bounds() {
    let fallback = FallbackVision::new(vec![
        scripted("primary", Err(VisionError::new("timeout", "timed out"))),
        scripted(
            "backup",
            Err(VisionError::new("invalid_response", "y".repeat(1000))),
        ),
    ]);
    let err = fallback.ask(PNG, "hi", &AskOptions::default()).unwrap_err();
    assert_eq!(err.code, "fallback_failed");
    assert!(err.message.contains("primary"));
    assert!(err.message.contains("backup"));
    assert!(err.message.contains("timeout"));
    assert!(err.message.chars().count() <= 512);
    let empty = FallbackVision::new(Vec::new());
    assert_eq!(
        empty
            .ask(PNG, "hi", &AskOptions::default())
            .unwrap_err()
            .code,
        "fallback_failed"
    );
}
