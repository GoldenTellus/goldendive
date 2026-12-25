mod support;

use std::collections::HashMap;
use std::time::Duration;

use gd_agent::{
    run_session_with, AgentEvent, CollectAgentEvents, ModelPlanner, ModelPlannerConfig,
    PlannerError, PlannerInitError, SessionConfig, SessionOptions, StopReason,
};
use gd_config::{Config, ProviderConfig};
use gd_core::FakeExecutor;
use gd_model::{
    EgressPolicy, ProviderClient, ProviderEndpoint, ProviderKind, ProviderOptions, RetryPolicy,
    SecretSource, SecretString, Usage,
};
use gd_protocol::Mode;
use serde_json::json;
use support::*;

fn bg_cfg() -> SessionConfig {
    SessionConfig {
        mode: Mode::Background,
        width: Some(1280),
        height: Some(800),
        limits: Default::default(),
        timeout_ms: Some(1000),
    }
}

fn planner_for(
    kind: ProviderKind,
    base_url: String,
    model: &str,
    secret: &str,
    config: ModelPlannerConfig,
) -> ModelPlanner {
    let client = ProviderClient::new(
        ProviderEndpoint::custom(kind, base_url, model),
        EgressPolicy::for_local_tests(),
        SecretString::new(secret),
        ProviderOptions::default(),
    )
    .expect("local provider client");
    ModelPlanner::new(client, config)
}

fn planner_with_options(
    kind: ProviderKind,
    base_url: String,
    model: &str,
    secret: &str,
    options: ProviderOptions,
    config: ModelPlannerConfig,
) -> ModelPlanner {
    let client = ProviderClient::new(
        ProviderEndpoint::custom(kind, base_url, model),
        EgressPolicy::for_local_tests(),
        SecretString::new(secret),
        options,
    )
    .expect("local provider client");
    ModelPlanner::new(client, config)
}

#[tokio::test]
async fn openai_streaming_deltas_events_usage_and_redaction() {
    let events = vec![
        sse_data(r#"{"choices":[{"delta":{"content":"say \"hi\"\n"}}]}"#),
        sse_data(r#"{"choices":[{"delta":{"content":"done \"ok\""}}]}"#),
        sse_data(r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#),
        sse_data(
            r#"{"choices":[],"usage":{"prompt_tokens":5,"completion_tokens":7,"total_tokens":12}}"#,
        ),
        sse_data("[DONE]"),
    ];
    let (base, server) = serve_sse_once(events);
    let mut planner = planner_for(
        ProviderKind::OpenAi,
        format!("{base}/v1"),
        "gpt-test",
        "sk-openai-secret",
        ModelPlannerConfig::default(),
    );
    let exec = FakeExecutor::new();
    let events = CollectAgentEvents::new();
    let opts = SessionOptions {
        events: Some(&events),
        ..SessionOptions::default()
    };
    let outcome =
        run_session_with(&mut planner, &exec, "say hi and finish", &bg_cfg(), &opts).await;
    assert_eq!(outcome.stop, StopReason::Done);
    assert_eq!(outcome.said, vec!["hi".to_string()]);
    assert_eq!(outcome.done.as_deref(), Some("ok"));
    assert_eq!(outcome.turns, 1);
    assert_eq!(outcome.usage, Usage::new(5, 7));
    assert_eq!(planner.usage(), Usage::new(5, 7));
    assert_eq!(exec.dispatched_ops(), vec!["control.say", "control.done"]);
    let debug = format!("{planner:?}");
    assert!(!debug.contains("sk-openai-secret"), "{debug}");
    assert!(!debug.contains("sk-openai-secret"));

    let seen = events.events();
    assert!(seen.iter().any(|event| matches!(
        event,
        AgentEvent::PlannerDelta { text, .. } if text.contains("say")
    )));
    assert!(seen.iter().any(|event| matches!(
        event,
        AgentEvent::Usage { usage, total, .. }
            if *usage == Usage::new(5, 7) && *total == Usage::new(5, 7)
    )));
    assert!(seen.iter().any(|event| matches!(
        event,
        AgentEvent::Closing {
            may_finish_early: true,
            ..
        }
    )));
    assert!(seen.iter().any(|event| matches!(
        event,
        AgentEvent::Stopped {
            reason: StopReason::Done,
            ..
        }
    )));

    let captured = server.await.unwrap();
    assert_eq!(captured.len(), 1);
    let request = &captured[0];
    assert_eq!(request.method, "POST");
    assert_eq!(request.target, "/v1/chat/completions");
    assert_eq!(
        request.header("authorization"),
        Some("Bearer sk-openai-secret")
    );
    assert_eq!(request.header("accept"), Some("text/event-stream"));
    let body = request.body_json();
    assert_eq!(body["model"], "gpt-test");
    assert_eq!(body["stream"], true);
    assert_eq!(body["stream_options"]["include_usage"], true);
    assert!(body["messages"][0]["content"]
        .as_str()
        .unwrap()
        .contains("goldendive"));
    assert_eq!(body["messages"][1]["role"], "user");
    assert_eq!(body["messages"][1]["content"], "say hi and finish");
    assert!(body["tools"]
        .as_array()
        .unwrap()
        .iter()
        .any(|tool| tool["function"]["name"] == "click"));
}

#[tokio::test]
async fn openai_compatible_non_streaming_tool_call_executes_and_records_tool_message() {
    let response = json!({
        "choices": [{
            "message": {
                "role": "assistant",
                "content": "done \"clicked\"",
                "tool_calls": [{
                    "id": "call_1",
                    "type": "function",
                    "function": {"name": "click", "arguments": "{\"x\":10,\"y\":20}"}
                }]
            },
            "finish_reason": "tool_calls"
        }],
        "usage": {"prompt_tokens": 3, "completion_tokens": 4, "total_tokens": 7}
    });
    let (base, server) = serve_json_once(200, &response.to_string());
    let config = ModelPlannerConfig {
        stream: false,
        ..ModelPlannerConfig::default()
    };
    let mut planner = planner_for(
        ProviderKind::OpenAiCompatible,
        format!("{base}/v1"),
        "compat-test",
        "sk-compat-secret",
        config,
    );
    let exec = FakeExecutor::new();
    let events = CollectAgentEvents::new();
    let opts = SessionOptions {
        events: Some(&events),
        ..SessionOptions::default()
    };
    let outcome = run_session_with(&mut planner, &exec, "click it", &bg_cfg(), &opts).await;
    assert_eq!(outcome.stop, StopReason::Done);
    assert_eq!(outcome.done.as_deref(), Some("clicked"));
    assert_eq!(outcome.usage, Usage::new(3, 4));
    assert_eq!(exec.dispatched_ops(), vec!["pointer.click", "control.done"]);
    let seen = events.events();
    assert!(seen.iter().any(|event| matches!(
        event,
        AgentEvent::ThreadMessage {
            role: gd_agent::Role::Tool,
            content,
            ..
        } if content.contains("confirmed")
    )));
    assert!(seen.iter().any(|event| matches!(
        event,
        AgentEvent::ThreadMessage {
            role: gd_agent::Role::Assistant,
            tool_call_count: 1,
            ..
        }
    )));

    let captured = server.await.unwrap();
    let request = &captured[0];
    assert_eq!(request.target, "/v1/chat/completions");
    assert_eq!(request.header("accept"), Some("application/json"));
    let body = request.body_json();
    assert_eq!(body["model"], "compat-test");
    assert_eq!(body["stream"], false);
}

#[tokio::test]
async fn qwen_streaming_and_non_streaming_paths_use_dashscope_compatible_wire() {
    let events = vec![
        sse_data(r#"{"choices":[{"delta":{"content":"say \"qwen\"\ndone \"ok\""}}]}"#),
        sse_data(r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#),
        sse_data("[DONE]"),
    ];
    let (base, streaming_server) = serve_sse_once(events);
    let mut planner = planner_for(
        ProviderKind::Qwen,
        format!("{base}/compatible-mode/v1"),
        "qwen-plus",
        "sk-qwen-secret",
        ModelPlannerConfig::default(),
    );
    let exec = FakeExecutor::new();
    let outcome = run_session_with(
        &mut planner,
        &exec,
        "qwen goal",
        &bg_cfg(),
        &SessionOptions::default(),
    )
    .await;
    assert_eq!(outcome.stop, StopReason::Done);
    assert_eq!(outcome.said, vec!["qwen".to_string()]);
    let captured = streaming_server.await.unwrap();
    assert_eq!(captured[0].target, "/compatible-mode/v1/chat/completions");
    assert_eq!(
        captured[0].header("authorization"),
        Some("Bearer sk-qwen-secret")
    );
    assert_eq!(captured[0].body_json()["stream"], true);

    let response = json!({
        "choices": [{
            "message": {"role": "assistant", "content": "done \"qwen-json\""},
            "finish_reason": "stop"
        }],
        "usage": {"prompt_tokens": 1, "completion_tokens": 2, "total_tokens": 3}
    });
    let (base, json_server) = serve_json_once(200, &response.to_string());
    let config = ModelPlannerConfig {
        stream: false,
        ..ModelPlannerConfig::default()
    };
    let mut planner = planner_for(
        ProviderKind::Qwen,
        format!("{base}/compatible-mode/v1"),
        "qwen-plus",
        "sk-qwen-secret",
        config,
    );
    let exec = FakeExecutor::new();
    let outcome = run_session_with(
        &mut planner,
        &exec,
        "qwen json goal",
        &bg_cfg(),
        &SessionOptions::default(),
    )
    .await;
    assert_eq!(outcome.stop, StopReason::Done);
    assert_eq!(outcome.done.as_deref(), Some("qwen-json"));
    let captured = json_server.await.unwrap();
    assert_eq!(captured[0].target, "/compatible-mode/v1/chat/completions");
    assert_eq!(captured[0].body_json()["stream"], false);
}

#[tokio::test]
async fn anthropic_streaming_tool_use_accumulates_partial_json_and_usage() {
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
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"done \"anth\""}}"#,
        ),
        sse_named(
            "content_block_start",
            r#"{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_9","name":"click","input":{}}}"#,
        ),
        sse_named(
            "content_block_delta",
            r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"x\":10,"}}"#,
        ),
        sse_named(
            "content_block_delta",
            r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"\"y\":20}"}}"#,
        ),
        sse_named(
            "message_delta",
            r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":6}}"#,
        ),
        sse_named("message_stop", r#"{"type":"message_stop"}"#),
    ];
    let (base, server) = serve_sse_once(events);
    let mut planner = planner_for(
        ProviderKind::Anthropic,
        base,
        "claude-test",
        "sk-anth-secret",
        ModelPlannerConfig::default(),
    );
    let exec = FakeExecutor::new();
    let events = CollectAgentEvents::new();
    let opts = SessionOptions {
        events: Some(&events),
        ..SessionOptions::default()
    };
    let outcome = run_session_with(&mut planner, &exec, "click and finish", &bg_cfg(), &opts).await;
    assert_eq!(outcome.stop, StopReason::Done);
    assert_eq!(outcome.done.as_deref(), Some("anth"));
    assert_eq!(outcome.usage, Usage::new(10, 6));
    assert_eq!(exec.dispatched_ops(), vec!["pointer.click", "control.done"]);
    let seen = events.events();
    assert!(seen.iter().any(|event| matches!(
        event,
        AgentEvent::PlannerToolCallDelta {
            id: Some(id),
            name: Some(name),
            ..
        } if id == "toolu_9" && name == "click"
    )));

    let captured = server.await.unwrap();
    let request = &captured[0];
    assert_eq!(request.target, "/v1/messages");
    assert_eq!(request.header("x-api-key"), Some("sk-anth-secret"));
    assert_eq!(request.header("anthropic-version"), Some("2023-06-01"));
    assert_eq!(request.header("accept"), Some("text/event-stream"));
    let body = request.body_json();
    assert_eq!(body["model"], "claude-test");
    assert_eq!(body["stream"], true);
    assert_eq!(body["max_tokens"], 1024);
    assert!(body["system"].as_str().unwrap().contains("goldendive"));
    assert_eq!(
        body["messages"][0]["content"][0]["text"],
        "click and finish"
    );
    assert_eq!(body["tools"][0]["input_schema"]["type"], "object");
}

#[tokio::test]
async fn anthropic_non_streaming_text_returns_done() {
    let response = json!({
        "content": [{"type": "text", "text": "done \"anth-json\""}],
        "stop_reason": "end_turn",
        "usage": {"input_tokens": 3, "output_tokens": 4}
    });
    let (base, server) = serve_json_once(200, &response.to_string());
    let config = ModelPlannerConfig {
        stream: false,
        ..ModelPlannerConfig::default()
    };
    let mut planner = planner_for(
        ProviderKind::Anthropic,
        base,
        "claude-test",
        "sk-anth-secret",
        config,
    );
    let exec = FakeExecutor::new();
    let outcome = run_session_with(
        &mut planner,
        &exec,
        "finish",
        &bg_cfg(),
        &SessionOptions::default(),
    )
    .await;
    assert_eq!(outcome.stop, StopReason::Done);
    assert_eq!(outcome.done.as_deref(), Some("anth-json"));
    assert_eq!(outcome.usage, Usage::new(3, 4));
    let captured = server.await.unwrap();
    assert_eq!(captured[0].target, "/v1/messages");
    assert_eq!(captured[0].body_json()["stream"], false);
}

#[tokio::test]
async fn gemini_streaming_text_and_non_streaming_tool_call() {
    let events = vec![
        sse_data(r#"{"candidates":[{"content":{"parts":[{"text":"say \"gem\"\n"}]}}]}"#),
        sse_data(r#"{"candidates":[{"content":{"parts":[{"text":"done \"ok\""}]}}]}"#),
        sse_data(
            r#"{"candidates":[{"content":{"parts":[]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":3,"candidatesTokenCount":4,"totalTokenCount":7}}"#,
        ),
    ];
    let (base, server) = serve_sse_once(events);
    let mut planner = planner_for(
        ProviderKind::Gemini,
        format!("{base}/v1beta"),
        "gemini-test",
        "sk-gem-secret",
        ModelPlannerConfig::default(),
    );
    let exec = FakeExecutor::new();
    let outcome = run_session_with(
        &mut planner,
        &exec,
        "gemini goal",
        &bg_cfg(),
        &SessionOptions::default(),
    )
    .await;
    assert_eq!(outcome.stop, StopReason::Done);
    assert_eq!(outcome.said, vec!["gem".to_string()]);
    assert_eq!(outcome.usage, Usage::new(3, 4));
    let captured = server.await.unwrap();
    let request = &captured[0];
    assert_eq!(
        request.target,
        "/v1beta/models/gemini-test:streamGenerateContent?alt=sse"
    );
    assert_eq!(request.header("x-goog-api-key"), Some("sk-gem-secret"));
    assert_eq!(request.header("accept"), Some("text/event-stream"));
    let body = request.body_json();
    assert!(body["systemInstruction"]["parts"][0]["text"]
        .as_str()
        .unwrap()
        .contains("goldendive"));
    assert_eq!(body["contents"][0]["parts"][0]["text"], "gemini goal");
    assert_eq!(body["tools"][0]["functionDeclarations"][0]["name"], "say");

    let response = json!({
        "candidates": [{
            "content": {
                "parts": [
                    {"functionCall": {"name": "click", "args": {"x": 10, "y": 20}}},
                    {"text": "done \"gem-clicked\""}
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
    let (base, json_server) = serve_json_once(200, &response.to_string());
    let config = ModelPlannerConfig {
        stream: false,
        ..ModelPlannerConfig::default()
    };
    let mut planner = planner_for(
        ProviderKind::Gemini,
        format!("{base}/v1beta"),
        "gemini-test",
        "sk-gem-secret",
        config,
    );
    let exec = FakeExecutor::new();
    let outcome = run_session_with(
        &mut planner,
        &exec,
        "gemini click",
        &bg_cfg(),
        &SessionOptions::default(),
    )
    .await;
    assert_eq!(outcome.stop, StopReason::Done);
    assert_eq!(outcome.done.as_deref(), Some("gem-clicked"));
    assert_eq!(exec.dispatched_ops(), vec!["pointer.click", "control.done"]);
    let captured = json_server.await.unwrap();
    assert_eq!(
        captured[0].target,
        "/v1beta/models/gemini-test:generateContent"
    );
    assert_eq!(captured[0].header("accept"), Some("application/json"));
    assert_eq!(
        captured[0].body_json()["contents"][0]["parts"][0]["text"],
        "gemini click"
    );
}

#[tokio::test]
async fn config_provider_selection_secret_source_and_missing_key_never_log_secret() {
    let events = vec![
        sse_data(r#"{"choices":[{"delta":{"content":"done \"cfg\""}}]}"#),
        sse_data(r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#),
        sse_data("[DONE]"),
    ];
    let (base, server) = serve_sse_once(events);
    let provider = ProviderConfig {
        name: "custom-openai".into(),
        base_url: format!("{base}/v1"),
        model: "cfg-model".into(),
        api_key_env: Some("CUSTOM_TEST_KEY".into()),
        convention: "pixels".into(),
        stream: true,
        live: true,
    };
    let cfg = Config {
        providers: vec![provider],
        provider: Some("custom-openai".into()),
        poll_ms: 250,
        traces: false,
        allowed_providers: Vec::new(),
        allowed_deciders: Vec::new(),
    };
    let mut secrets = HashMap::new();
    secrets.insert("CUSTOM_TEST_KEY".to_string(), "sk-cfg-secret".to_string());
    let secret_source: &dyn SecretSource = &secrets;
    let mut planner = ModelPlanner::from_config(
        &cfg,
        None,
        secret_source,
        EgressPolicy::for_local_tests(),
        ProviderOptions::default(),
        ModelPlannerConfig::default(),
    )
    .expect("planner from config");
    let debug = format!("{planner:?}");
    assert!(!debug.contains("sk-cfg-secret"), "{debug}");
    let exec = FakeExecutor::new();
    let outcome = run_session_with(
        &mut planner,
        &exec,
        "cfg goal",
        &bg_cfg(),
        &SessionOptions::default(),
    )
    .await;
    assert_eq!(outcome.stop, StopReason::Done);
    let captured = server.await.unwrap();
    assert_eq!(
        captured[0].header("authorization"),
        Some("Bearer sk-cfg-secret")
    );
    assert_eq!(captured[0].body_json()["model"], "cfg-model");

    let empty: HashMap<String, String> = HashMap::new();
    let empty_source: &dyn SecretSource = &empty;
    let err = ModelPlanner::from_config(
        &cfg,
        None,
        empty_source,
        EgressPolicy::for_local_tests(),
        ProviderOptions::default(),
        ModelPlannerConfig::default(),
    )
    .expect_err("missing key must fail");
    assert!(matches!(err, PlannerInitError::Transport(_)));
    assert!(err.to_string().contains("CUSTOM_TEST_KEY"));
    assert!(!err.to_string().contains("sk-cfg-secret"));

    let unknown = ModelPlanner::from_config(
        &cfg,
        Some("nope"),
        secret_source,
        EgressPolicy::for_local_tests(),
        ProviderOptions::default(),
        ModelPlannerConfig::default(),
    )
    .expect_err("unknown provider must fail");
    assert!(matches!(unknown, PlannerInitError::Config(_)));
}

#[tokio::test]
async fn provider_refusal_stops_without_execution() {
    let events = vec![
        sse_data(r#"{"choices":[{"delta":{},"finish_reason":"content_filter"}]}"#),
        sse_data("[DONE]"),
    ];
    let (base, server) = serve_sse_once(events);
    let mut planner = planner_for(
        ProviderKind::OpenAi,
        format!("{base}/v1"),
        "gpt-test",
        "sk-openai-secret",
        ModelPlannerConfig::default(),
    );
    let exec = FakeExecutor::new();
    let events = CollectAgentEvents::new();
    let opts = SessionOptions {
        events: Some(&events),
        ..SessionOptions::default()
    };
    let outcome = run_session_with(&mut planner, &exec, "do risky thing", &bg_cfg(), &opts).await;
    assert!(
        matches!(outcome.stop, StopReason::Refused(_)),
        "{:?}",
        outcome.stop
    );
    assert!(exec.dispatched_ops().is_empty());
    assert!(events.events().iter().any(|event| matches!(
        event,
        AgentEvent::Stopped {
            reason: StopReason::Refused(_),
            ..
        }
    )));
    let _ = server.await;
}

#[tokio::test]
async fn malformed_tool_arguments_get_feedback_and_do_not_execute() {
    let malformed_turn = vec![
        sse_named(
            "message_start",
            r#"{"type":"message_start","message":{"usage":{"input_tokens":2,"output_tokens":0}}}"#,
        ),
        sse_named(
            "content_block_start",
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"toolu_bad","name":"click","input":{}}}"#,
        ),
        sse_named(
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"x\":"}}"#,
        ),
        sse_named(
            "message_delta",
            r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":1}}"#,
        ),
        sse_named("message_stop", r#"{"type":"message_stop"}"#),
    ];
    let corrected_turn = vec![
        sse_named(
            "message_start",
            r#"{"type":"message_start","message":{"usage":{"input_tokens":3,"output_tokens":0}}}"#,
        ),
        sse_named(
            "content_block_start",
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        ),
        sse_named(
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"done \"fixed\""}}"#,
        ),
        sse_named(
            "message_delta",
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":2}}"#,
        ),
        sse_named("message_stop", r#"{"type":"message_stop"}"#),
    ];
    let (base, server) = spawn_server(vec![
        MockReply::sse(malformed_turn),
        MockReply::sse(corrected_turn),
    ]);
    let mut planner = planner_for(
        ProviderKind::Anthropic,
        base,
        "claude-test",
        "sk-anth-secret",
        ModelPlannerConfig::default(),
    );
    let exec = FakeExecutor::new();
    let events = CollectAgentEvents::new();
    let opts = SessionOptions {
        events: Some(&events),
        ..SessionOptions::default()
    };
    let outcome = run_session_with(&mut planner, &exec, "click it", &bg_cfg(), &opts).await;
    assert_eq!(outcome.stop, StopReason::Done);
    assert_eq!(outcome.turns, 2);
    assert_eq!(outcome.done.as_deref(), Some("fixed"));
    assert_eq!(exec.dispatched_ops(), vec!["control.done"]);
    assert_eq!(outcome.usage, Usage::new(5, 3));
    let seen = events.events();
    assert!(seen.iter().any(|event| matches!(
        event,
        AgentEvent::ToolCallMalformed { name, .. } if name == "click"
    )));
    assert!(seen.iter().any(|event| matches!(
        event,
        AgentEvent::Feedback { text, .. } if text.contains("malformed tool calls")
    )));

    let captured = server.await.unwrap();
    assert_eq!(captured.len(), 2);
    let second = captured[1].body_json();
    let text = second["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|message| message.get("content").and_then(|content| content.as_str()))
        .collect::<Vec<_>>()
        .join("\n");
    // Feedback is delivered through the last user content block.
    let last_content = second["messages"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .to_string();
    assert!(
        last_content.contains("malformed tool calls"),
        "{last_content} {text}"
    );
}

#[tokio::test]
async fn retryable_transport_errors_retry_within_bounded_policy() {
    let events = vec![
        sse_data(r#"{"choices":[{"delta":{"content":"done \"retry-ok\""}}]}"#),
        sse_data(r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#),
        sse_data("[DONE]"),
    ];
    let (base, server) = spawn_server(vec![
        MockReply::status(429, r#"{"error":{"message":"rate limited"}}"#),
        MockReply::sse(events),
    ]);
    let options = ProviderOptions {
        retry: RetryPolicy::bounded(2, Duration::ZERO, Duration::ZERO, Duration::from_millis(50)),
        ..ProviderOptions::default()
    };
    let mut planner = planner_with_options(
        ProviderKind::OpenAi,
        format!("{base}/v1"),
        "gpt-test",
        "sk-openai-secret",
        options,
        ModelPlannerConfig::default(),
    );
    let exec = FakeExecutor::new();
    let outcome = run_session_with(
        &mut planner,
        &exec,
        "retry goal",
        &bg_cfg(),
        &SessionOptions::default(),
    )
    .await;
    assert_eq!(outcome.stop, StopReason::Done);
    assert_eq!(outcome.done.as_deref(), Some("retry-ok"));
    let captured = server.await.unwrap();
    assert_eq!(captured.len(), 2);
}

#[test]
fn tools_parse_partial_and_unknown_arguments_are_errors() {
    use gd_agent::tool_call_to_line;
    use gd_model::ToolCall;

    assert!(
        tool_call_to_line(&ToolCall::new("1", "click", r#"{"x":10,"y":20}"#))
            .unwrap()
            .starts_with("click 10 20")
    );
    assert!(tool_call_to_line(&ToolCall::new("1", "click", r#"{"x":"#)).is_err());
    assert!(tool_call_to_line(&ToolCall::new("1", "shell", "{}")).is_err());
    assert!(
        tool_call_to_line(&ToolCall::new("1", "type_text", r#"{"text":"a\"b"}"#))
            .unwrap()
            .contains("\\\"")
    );
    assert!(matches!(
        PlannerError::Refused("x".into()).to_string().as_str(),
        "planner refused: x"
    ));
}
