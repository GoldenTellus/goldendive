mod support;

use gd_model::{
    CancelToken, ChatRequest, ChatStreamEvent, FailureKind, Message, ProviderKind, ProviderOptions,
    StopReason, ToolCall, ToolDefinition, TransportError, Usage,
};
use serde_json::json;
use support::*;

#[tokio::test]
async fn anthropic_chat_non_streaming_normalizes_content_tools_usage_and_stop() {
    let response = json!({
        "content": [
            {"type": "text", "text": "hi"},
            {"type": "tool_use", "id": "toolu_1", "name": "look", "input": {"q": "x"}}
        ],
        "stop_reason": "tool_use",
        "usage": {"input_tokens": 3, "output_tokens": 4}
    });
    let (base, server) = serve_json_once(200, &response.to_string()).await;
    let client = local_client(
        ProviderKind::Anthropic,
        base,
        "claude-test",
        "sk-anth-secret",
        ProviderOptions::default(),
    );
    let request = ChatRequest::new([
        Message::user("hi"),
        Message::assistant("").with_tool_calls(vec![ToolCall::new(
            "toolu_1",
            "look",
            "{\"q\":\"x\"}",
        )]),
        Message::tool("toolu_1", "look", "result"),
        Message::user("done"),
    ])
    .with_system("be nice")
    .with_max_tokens(256)
    .with_tools(vec![
        ToolDefinition::new("look", json!({"type": "object"})).with_description("look it up")
    ]);
    let response = client.chat(&request).await.unwrap();
    assert_eq!(response.text, "hi");
    assert_eq!(
        response.tool_calls,
        vec![ToolCall::new("toolu_1", "look", "{\"q\":\"x\"}")]
    );
    assert_eq!(response.usage, Some(Usage::new(3, 4)));
    assert_eq!(response.stop_reason, Some(StopReason::ToolUse));

    let captured = server.await.unwrap();
    assert_eq!(captured.target, "/v1/messages");
    assert_eq!(captured.header("x-api-key"), Some("sk-anth-secret"));
    assert_eq!(captured.header("anthropic-version"), Some("2023-06-01"));
    assert_eq!(captured.header("accept"), Some("application/json"));
    let body = captured.body_json();
    assert_eq!(body["model"], "claude-test");
    assert_eq!(body["max_tokens"], 256);
    assert_eq!(body["stream"], false);
    assert_eq!(body["system"], "be nice");
    assert_eq!(body["messages"][0]["content"][0]["text"], "hi");
    assert_eq!(body["messages"][1]["content"][0]["type"], "tool_use");
    assert_eq!(body["messages"][1]["content"][0]["input"]["q"], "x");
    assert_eq!(body["messages"][2]["content"][0]["type"], "tool_result");
    assert_eq!(body["messages"][2]["content"][0]["tool_use_id"], "toolu_1");
    assert_eq!(body["tools"][0]["name"], "look");
    assert_eq!(body["tools"][0]["input_schema"]["type"], "object");
}

#[tokio::test]
async fn anthropic_streaming_normalizes_text_tools_usage_and_done() {
    let events = vec![
        sse_named(
            "message_start",
            r#"{"type":"message_start","message":{"usage":{"input_tokens":10,"output_tokens":0}}}"#,
        ),
        sse_named(
            "content_block_start",
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        ),
        sse_named(
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hel"}}"#,
        ),
        sse_named(
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"lo"}}"#,
        ),
        sse_named(
            "content_block_start",
            r#"{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_9","name":"click","input":{}}}"#,
        ),
        sse_named(
            "content_block_delta",
            r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"x\":2}"}}"#,
        ),
        sse_named(
            "message_delta",
            r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":6}}"#,
        ),
        sse_named("message_stop", r#"{"type":"message_stop"}"#),
    ];
    let (base, server) = serve_sse_once(events).await;
    let client = local_client(
        ProviderKind::Anthropic,
        base,
        "claude-test",
        "sk-anth-secret",
        ProviderOptions::default(),
    );
    let mut seen = Vec::new();
    let cancel = CancelToken::new();
    let response = client
        .stream_chat(
            &ChatRequest::new([Message::user("hi")]).with_max_tokens(64),
            &cancel,
            |event| seen.push(event),
        )
        .await
        .unwrap();

    assert_eq!(seen[0], ChatStreamEvent::Delta("Hel".into()));
    assert_eq!(seen[1], ChatStreamEvent::Delta("lo".into()));
    assert_eq!(
        seen[2],
        ChatStreamEvent::ToolCallDelta {
            index: 1,
            id: Some("toolu_9".into()),
            name: Some("click".into()),
            arguments_delta: String::new()
        }
    );
    assert_eq!(
        seen[3],
        ChatStreamEvent::ToolCallDelta {
            index: 1,
            id: None,
            name: None,
            arguments_delta: "{\"x\":2}".into()
        }
    );
    assert_eq!(seen[4], ChatStreamEvent::Usage(Usage::new(10, 6)));
    assert_eq!(seen[5], ChatStreamEvent::Done(Some(StopReason::ToolUse)));
    assert_eq!(seen.len(), 6);

    assert_eq!(response.text, "Hello");
    assert_eq!(
        response.tool_calls,
        vec![ToolCall::new("toolu_9", "click", "{\"x\":2}")]
    );
    assert_eq!(response.usage, Some(Usage::new(10, 6)));
    assert_eq!(response.stop_reason, Some(StopReason::ToolUse));

    let captured = server.await.unwrap();
    assert_eq!(captured.target, "/v1/messages");
    assert_eq!(captured.header("accept"), Some("text/event-stream"));
    assert_eq!(captured.body_json()["stream"], true);
}

#[tokio::test]
async fn anthropic_stream_error_event_is_classified_and_redacted() {
    let events = vec![sse_named(
        "error",
        r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded sk-anth-secret"}}"#,
    )];
    let (base, server) = serve_sse_once(events).await;
    let client = local_client(
        ProviderKind::Anthropic,
        base,
        "claude-test",
        "sk-anth-secret",
        ProviderOptions::default(),
    );
    let mut seen = Vec::new();
    let cancel = CancelToken::new();
    let err = client
        .stream_chat(&ChatRequest::new([Message::user("hi")]), &cancel, |event| {
            seen.push(event)
        })
        .await
        .unwrap_err();
    assert!(matches!(err, TransportError::Stream(_)));
    assert_eq!(err.failure_kind(), FailureKind::Busy);
    let rendered = err.to_string();
    assert!(!rendered.contains("sk-anth-secret"), "{rendered}");
    assert!(rendered.contains("[REDACTED]"), "{rendered}");
    assert!(seen.iter().any(|event| matches!(
        event,
        ChatStreamEvent::Error(message) if message.contains("[REDACTED]")
    )));
    let _ = server.await;
}
