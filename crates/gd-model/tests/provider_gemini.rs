mod support;

use gd_model::{
    CancelToken, ChatRequest, ChatStreamEvent, FailureKind, Message, ProviderKind, ProviderOptions,
    StopReason, ToolCall, ToolDefinition, TransportError, Usage,
};
use serde_json::json;
use support::*;

#[tokio::test]
async fn gemini_chat_non_streaming_normalizes_content_tools_usage_and_stop() {
    let response = json!({
        "candidates": [{
            "content": {
                "parts": [
                    {"text": "hi"},
                    {"functionCall": {"name": "look", "args": {"q": "x"}}}
                ]
            },
            "finishReason": "STOP"
        }],
        "usageMetadata": {
            "promptTokenCount": 3,
            "candidatesTokenCount": 4,
            "totalTokenCount": 7
        }
    });
    let (base, server) = serve_json_once(200, &response.to_string()).await;
    let client = local_client(
        ProviderKind::Gemini,
        format!("{base}/v1beta"),
        "gemini-test",
        "sk-gem-secret",
        ProviderOptions::default(),
    );
    let request = ChatRequest::new([
        Message::user("hi"),
        Message::assistant("").with_tool_calls(vec![ToolCall::new(
            "call_1",
            "look",
            "{\"q\":\"x\"}",
        )]),
        Message::tool("call_1", "look", "{\"answer\":42}"),
    ])
    .with_system("be nice")
    .with_max_tokens(128)
    .with_tools(vec![ToolDefinition::new("look", json!({"type": "object"}))]);
    let response = client.chat(&request).await.unwrap();
    assert_eq!(response.text, "hi");
    assert_eq!(
        response.tool_calls,
        vec![ToolCall::new("call_1", "look", "{\"q\":\"x\"}")]
    );
    assert_eq!(response.usage, Some(Usage::new(3, 4)));
    assert_eq!(response.stop_reason, Some(StopReason::ToolUse));

    let captured = server.await.unwrap();
    assert_eq!(
        captured.target,
        "/v1beta/models/gemini-test:generateContent"
    );
    assert_eq!(captured.header("x-goog-api-key"), Some("sk-gem-secret"));
    assert_eq!(captured.header("accept"), Some("application/json"));
    assert!(!captured.target.contains("sk-gem-secret"));
    let body = captured.body_json();
    assert_eq!(body["systemInstruction"]["parts"][0]["text"], "be nice");
    assert_eq!(body["contents"][0]["role"], "user");
    assert_eq!(body["contents"][0]["parts"][0]["text"], "hi");
    assert_eq!(body["contents"][1]["role"], "model");
    assert_eq!(
        body["contents"][1]["parts"][0]["functionCall"]["name"],
        "look"
    );
    assert_eq!(
        body["contents"][1]["parts"][0]["functionCall"]["args"]["q"],
        "x"
    );
    assert_eq!(
        body["contents"][2]["parts"][0]["functionResponse"]["name"],
        "look"
    );
    assert_eq!(
        body["contents"][2]["parts"][0]["functionResponse"]["response"]["answer"],
        42
    );
    assert_eq!(body["tools"][0]["functionDeclarations"][0]["name"], "look");
    assert_eq!(body["generationConfig"]["maxOutputTokens"], 128);
}

#[tokio::test]
async fn gemini_streaming_normalizes_text_tools_usage_and_done() {
    let events = vec![
        sse_data(
            r#"{"candidates":[{"content":{"parts":[{"text":"thinking","thought":true},{"text":"Hel"}]}}]}"#,
        ),
        sse_data(r#"{"candidates":[{"content":{"parts":[{"text":"lo"}]}}]}"#),
        sse_data(
            r#"{"candidates":[{"content":{"parts":[{"functionCall":{"name":"look","args":{"q":"x"}}}]}}]}"#,
        ),
        sse_data(
            r#"{"candidates":[{"content":{"parts":[]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":3,"candidatesTokenCount":4,"totalTokenCount":7}}"#,
        ),
    ];
    let (base, server) = serve_sse_once(events).await;
    let client = local_client(
        ProviderKind::Gemini,
        format!("{base}/v1beta"),
        "gemini-test",
        "sk-gem-secret",
        ProviderOptions::default(),
    );
    let mut seen = Vec::new();
    let cancel = CancelToken::new();
    let response = client
        .stream_chat(&ChatRequest::new([Message::user("hi")]), &cancel, |event| {
            seen.push(event)
        })
        .await
        .unwrap();

    assert_eq!(seen[0], ChatStreamEvent::Delta("Hel".into()));
    assert_eq!(seen[1], ChatStreamEvent::Delta("lo".into()));
    assert_eq!(
        seen[2],
        ChatStreamEvent::ToolCallDelta {
            index: 0,
            id: Some("call_1".into()),
            name: Some("look".into()),
            arguments_delta: "{\"q\":\"x\"}".into()
        }
    );
    assert_eq!(seen[3], ChatStreamEvent::Usage(Usage::new(3, 4)));
    assert_eq!(seen[4], ChatStreamEvent::Done(Some(StopReason::ToolUse)));
    assert_eq!(seen.len(), 5);

    assert_eq!(response.text, "Hello");
    assert_eq!(
        response.tool_calls,
        vec![ToolCall::new("call_1", "look", "{\"q\":\"x\"}")]
    );
    assert_eq!(response.usage, Some(Usage::new(3, 4)));
    assert_eq!(response.stop_reason, Some(StopReason::ToolUse));

    let captured = server.await.unwrap();
    assert_eq!(
        captured.target,
        "/v1beta/models/gemini-test:streamGenerateContent?alt=sse"
    );
    assert!(!captured.target.contains("sk-gem-secret"));
    assert_eq!(captured.header("x-goog-api-key"), Some("sk-gem-secret"));
    assert_eq!(captured.header("accept"), Some("text/event-stream"));
}

#[tokio::test]
async fn gemini_error_response_is_redacted() {
    let (base, server) = serve_json_once(
        200,
        r#"{"error":{"code":400,"message":"invalid key sk-gem-secret"}}"#,
    )
    .await;
    let client = local_client(
        ProviderKind::Gemini,
        format!("{base}/v1beta"),
        "gemini-test",
        "sk-gem-secret",
        ProviderOptions::default(),
    );
    let err = client
        .chat(&ChatRequest::new([Message::user("hi")]))
        .await
        .unwrap_err();
    assert!(matches!(err, TransportError::Stream(_)));
    assert_eq!(err.failure_kind(), FailureKind::Key);
    let rendered = err.to_string();
    assert!(!rendered.contains("sk-gem-secret"), "{rendered}");
    assert!(rendered.contains("[REDACTED]"), "{rendered}");
    let _ = server.await;
}
