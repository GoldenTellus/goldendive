mod support;

use gd_model::{
    CancelToken, ChatRequest, ChatStreamEvent, Message, ProviderEndpoint, ProviderKind,
    ProviderOptions, StopReason, ToolCall, ToolDefinition, TransportError, Usage,
};
use serde_json::json;
use support::*;

#[tokio::test]
async fn openai_chat_non_streaming_normalizes_content_tools_usage_and_stop() {
    let response = json!({
        "choices": [{
            "message": {
                "role": "assistant",
                "content": "hello",
                "tool_calls": [{
                    "id": "call_9",
                    "type": "function",
                    "function": {"name": "click", "arguments": "{\"x\":1}"}
                }]
            },
            "finish_reason": "tool_calls"
        }],
        "usage": {"prompt_tokens": 3, "completion_tokens": 4, "total_tokens": 7}
    });
    let (base, server) = serve_json_once(200, &response.to_string()).await;
    let client = local_client(
        ProviderKind::OpenAi,
        format!("{base}/v1"),
        "gpt-test",
        "sk-openai-secret",
        ProviderOptions::default(),
    );
    let request = ChatRequest::new([Message::user("hi")])
        .with_system("be brief")
        .with_tools(vec![ToolDefinition::new(
            "click",
            json!({"type": "object"}),
        )
        .with_description("click it")])
        .with_max_tokens(128)
        .with_temperature(0.2);
    let response = client.chat(&request).await.unwrap();
    assert_eq!(response.text, "hello");
    assert_eq!(
        response.tool_calls,
        vec![ToolCall::new("call_9", "click", "{\"x\":1}")]
    );
    assert_eq!(response.usage, Some(Usage::new(3, 4)));
    assert_eq!(response.stop_reason, Some(StopReason::ToolUse));

    let captured = server.await.unwrap();
    assert_eq!(captured.method, "POST");
    assert_eq!(captured.target, "/v1/chat/completions");
    assert_eq!(
        captured.header("authorization"),
        Some("Bearer sk-openai-secret")
    );
    assert_eq!(captured.header("accept"), Some("application/json"));
    assert!(captured
        .header("content-type")
        .is_some_and(|value| value.starts_with("application/json")));
    let body = captured.body_json();
    assert_eq!(body["model"], "gpt-test");
    assert_eq!(body["stream"], false);
    assert_eq!(body["max_tokens"], 128);
    assert_eq!(body["messages"][0]["role"], "system");
    assert_eq!(body["messages"][0]["content"], "be brief");
    assert_eq!(body["messages"][1]["content"], "hi");
    assert_eq!(body["tools"][0]["function"]["name"], "click");
    assert_eq!(body["tools"][0]["function"]["description"], "click it");
}

#[tokio::test]
async fn openai_streaming_normalizes_deltas_tools_usage_and_done() {
    let events = vec![
        sse_data(r#"{"choices":[{"delta":{"content":"hel"}}]}"#),
        sse_data(r#"{"choices":[{"delta":{"content":"lo"}}]}"#),
        sse_data(
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","function":{"name":"click","arguments":"{\"x\":"}}]}}]}"#,
        ),
        sse_data(
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"1}"}}]}}]}"#,
        ),
        sse_data(r#"{"choices":[{"delta":{},"finish_reason":"tool_calls"}]}"#),
        sse_data(
            r#"{"choices":[],"usage":{"prompt_tokens":5,"completion_tokens":7,"total_tokens":12}}"#,
        ),
        sse_data("[DONE]"),
    ];
    let (base, server) = serve_sse_once(events).await;
    let client = local_client(
        ProviderKind::OpenAi,
        format!("{base}/v1"),
        "gpt-test",
        "sk-openai-secret",
        ProviderOptions::default(),
    );
    let request = ChatRequest::new([Message::user("hi")]);
    let mut seen = Vec::new();
    let cancel = CancelToken::new();
    let response = client
        .stream_chat(&request, &cancel, |event| seen.push(event))
        .await
        .unwrap();

    assert_eq!(seen[0], ChatStreamEvent::Delta("hel".into()));
    assert_eq!(seen[1], ChatStreamEvent::Delta("lo".into()));
    assert!(matches!(
        &seen[2],
        ChatStreamEvent::ToolCallDelta { index: 0, id: Some(id), name: Some(name), arguments_delta }
            if id == "call_1" && name == "click" && arguments_delta == "{\"x\":"
    ));
    assert_eq!(
        seen[3],
        ChatStreamEvent::ToolCallDelta {
            index: 0,
            id: None,
            name: None,
            arguments_delta: "1}".into()
        }
    );
    assert_eq!(seen[4], ChatStreamEvent::Usage(Usage::new(5, 7)));
    assert_eq!(seen[5], ChatStreamEvent::Done(Some(StopReason::ToolUse)));
    assert_eq!(seen.len(), 6);

    assert_eq!(response.text, "hello");
    assert_eq!(
        response.tool_calls,
        vec![ToolCall::new("call_1", "click", "{\"x\":1}")]
    );
    assert_eq!(response.usage, Some(Usage::new(5, 7)));
    assert_eq!(response.stop_reason, Some(StopReason::ToolUse));

    let captured = server.await.unwrap();
    assert_eq!(captured.target, "/v1/chat/completions");
    assert_eq!(captured.header("accept"), Some("text/event-stream"));
    let body = captured.body_json();
    assert_eq!(body["stream"], true);
    assert_eq!(body["stream_options"]["include_usage"], true);
}

#[tokio::test]
async fn qwen_dashscope_uses_openai_compatible_endpoint_and_bearer() {
    let response = json!({
        "choices": [{"message": {"content": "qwen ok"}, "finish_reason": "stop"}],
        "usage": {"prompt_tokens": 1, "completion_tokens": 2, "total_tokens": 3}
    });
    let (base, server) = serve_json_once(200, &response.to_string()).await;
    let client = local_client(
        ProviderKind::Qwen,
        format!("{base}/compatible-mode/v1"),
        "qwen-plus",
        "sk-qwen-secret",
        ProviderOptions::default(),
    );
    let response = client
        .chat(&ChatRequest::new([Message::user("ping")]))
        .await
        .unwrap();
    assert_eq!(response.text, "qwen ok");
    assert_eq!(response.stop_reason, Some(StopReason::EndTurn));
    assert_eq!(response.usage, Some(Usage::new(1, 2)));

    let captured = server.await.unwrap();
    assert_eq!(captured.target, "/compatible-mode/v1/chat/completions");
    assert_eq!(
        captured.header("authorization"),
        Some("Bearer sk-qwen-secret")
    );
    let body = captured.body_json();
    assert_eq!(body["model"], "qwen-plus");
    assert_eq!(body["stream"], false);

    let endpoint = ProviderEndpoint::new(ProviderKind::Qwen, "qwen-plus");
    assert_eq!(
        endpoint.base_url(),
        "https://dashscope.aliyuncs.com/compatible-mode/v1"
    );
    assert_eq!(
        endpoint.api_key_env_names(),
        vec![
            "DASHSCOPE_API_KEY".to_string(),
            "GOLDENDIVE_KEY_QWEN".to_string()
        ]
    );
}

#[tokio::test]
async fn openai_stream_error_is_redacted() {
    let events = vec![sse_data(
        r#"{"error":{"message":"invalid key sk-stream-secret"}}"#,
    )];
    let (base, server) = serve_sse_once(events).await;
    let client = local_client(
        ProviderKind::OpenAi,
        format!("{base}/v1"),
        "gpt-test",
        "sk-stream-secret",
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
    assert_eq!(err.failure_kind(), gd_model::FailureKind::Key);
    let rendered = err.to_string();
    assert!(!rendered.contains("sk-stream-secret"), "{rendered}");
    assert!(rendered.contains("[REDACTED]"), "{rendered}");
    assert!(seen.iter().any(|event| matches!(
        event,
        ChatStreamEvent::Error(message) if message.contains("[REDACTED]")
    )));
    let _ = server.await;
}
