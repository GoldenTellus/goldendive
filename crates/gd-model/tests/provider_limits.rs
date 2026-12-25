mod support;

use std::time::{Duration, Instant};

use gd_model::{
    CancelToken, ChatRequest, ChatStreamEvent, Message, ProviderKind, ProviderOptions, SseLimits,
    TransportError,
};
use support::*;

fn openai_client(base: String, options: ProviderOptions) -> gd_model::ProviderClient {
    local_client(
        ProviderKind::OpenAi,
        format!("{base}/v1"),
        "gpt-test",
        "sk-limit",
        options,
    )
}

#[tokio::test]
async fn response_header_timeout_returns_timeout() {
    let (listener, addr) = bind_local().await;
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let _ = read_request(&mut stream).await;
        tokio::time::sleep(Duration::from_secs(5)).await;
    });
    let options = ProviderOptions {
        request_timeout: Duration::from_millis(50),
        connect_timeout: Duration::from_secs(1),
        read_timeout: Duration::from_secs(1),
        ..ProviderOptions::default()
    };
    let client = openai_client(format!("http://{addr}"), options);
    let result = tokio::time::timeout(
        Duration::from_secs(1),
        client.chat(&ChatRequest::new([Message::user("hi")])),
    )
    .await
    .expect("outer timeout");
    assert!(matches!(result, Err(TransportError::Timeout)), "{result:?}");
    server.abort();
}

#[tokio::test]
async fn non_stream_cancel_token_returns_cancelled() {
    let (listener, addr) = bind_local().await;
    let (received_tx, received_rx) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let _ = read_request(&mut stream).await;
        let _ = received_tx.send(());
        tokio::time::sleep(Duration::from_secs(5)).await;
    });
    let client = openai_client(format!("http://{addr}"), ProviderOptions::default());
    let cancel = CancelToken::new();
    let token = cancel.clone();
    let task = tokio::spawn(async move {
        client
            .chat_with_cancel(&ChatRequest::new([Message::user("hi")]), &token)
            .await
    });
    received_rx.await.unwrap();
    cancel.cancel();
    let result = tokio::time::timeout(Duration::from_millis(500), task)
        .await
        .expect("cancel returns promptly")
        .expect("task joins");
    assert!(
        matches!(result, Err(TransportError::Cancelled)),
        "{result:?}"
    );
    server.abort();
}

#[tokio::test]
async fn stream_read_timeout_returns_timeout_after_partial_event() {
    let (listener, addr) = bind_local().await;
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let _ = read_request(&mut stream).await;
        let _ = write_sse_start(&mut stream).await;
        let _ = write_sse_chunk(
            &mut stream,
            &sse_data(r#"{"choices":[{"delta":{"content":"a"}}]}"#),
        )
        .await;
        tokio::time::sleep(Duration::from_secs(5)).await;
    });
    let options = ProviderOptions {
        request_timeout: Duration::from_secs(2),
        connect_timeout: Duration::from_secs(1),
        read_timeout: Duration::from_millis(50),
        ..ProviderOptions::default()
    };
    let client = openai_client(format!("http://{addr}"), options);
    let mut seen = Vec::new();
    let result = tokio::time::timeout(
        Duration::from_secs(1),
        client.stream_chat(
            &ChatRequest::new([Message::user("hi")]),
            &CancelToken::new(),
            |event| seen.push(event),
        ),
    )
    .await
    .expect("outer timeout");
    assert!(matches!(result, Err(TransportError::Timeout)), "{result:?}");
    assert_eq!(seen, vec![ChatStreamEvent::Delta("a".into())]);
    server.abort();
}

#[tokio::test]
async fn stream_cancel_token_stops_promptly() {
    let (listener, addr) = bind_local().await;
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let _ = read_request(&mut stream).await;
        let _ = write_sse_start(&mut stream).await;
        let _ = write_sse_chunk(
            &mut stream,
            &sse_data(r#"{"choices":[{"delta":{"content":"first"}}]}"#),
        )
        .await;
        tokio::time::sleep(Duration::from_secs(5)).await;
    });
    let client = openai_client(format!("http://{addr}"), ProviderOptions::default());
    let cancel = CancelToken::new();
    let cancel_in_callback = cancel.clone();
    let mut seen = Vec::new();
    let started = Instant::now();
    let result = tokio::time::timeout(
        Duration::from_millis(500),
        client.stream_chat(&ChatRequest::new([Message::user("hi")]), &cancel, |event| {
            if matches!(event, ChatStreamEvent::Delta(_)) {
                cancel_in_callback.cancel();
            }
            seen.push(event);
        }),
    )
    .await
    .expect("cancel returns promptly");
    assert!(
        matches!(result, Err(TransportError::Cancelled)),
        "{result:?}"
    );
    assert!(started.elapsed() < Duration::from_millis(500));
    assert!(seen
        .iter()
        .any(|event| matches!(event, ChatStreamEvent::Delta(text) if text == "first")));
    server.abort();
}

#[tokio::test]
async fn aborted_stream_task_stops_without_done() {
    let (listener, addr) = bind_local().await;
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let _ = read_request(&mut stream).await;
        let _ = write_sse_start(&mut stream).await;
        let _ = write_sse_chunk(
            &mut stream,
            &sse_data(r#"{"choices":[{"delta":{"content":"one"}}]}"#),
        )
        .await;
        tokio::time::sleep(Duration::from_secs(5)).await;
    });
    let client = openai_client(format!("http://{addr}"), ProviderOptions::default());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let handle = tokio::spawn(async move {
        client
            .stream_chat(
                &ChatRequest::new([Message::user("hi")]),
                &CancelToken::new(),
                |event| {
                    let _ = tx.send(event);
                },
            )
            .await
    });
    let first = tokio::time::timeout(Duration::from_secs(1), rx.recv())
        .await
        .expect("first event")
        .expect("channel open");
    assert_eq!(first, ChatStreamEvent::Delta("one".into()));
    handle.abort();
    let outcome = tokio::time::timeout(Duration::from_millis(500), handle)
        .await
        .expect("aborted task finishes");
    assert!(outcome.unwrap_err().is_cancelled());
    assert!(rx.try_recv().is_err());
    server.abort();
}

#[tokio::test]
async fn response_byte_limit_and_sse_event_limit_are_enforced() {
    let events = vec![
        sse_data(r#"{"choices":[{"delta":{"content":"0123456789"}}]}"#),
        sse_data("[DONE]"),
    ];
    let (base, server) = serve_sse_once(events).await;
    let options = ProviderOptions {
        max_response_bytes: 16,
        ..ProviderOptions::default()
    };
    let client = openai_client(base, options);
    let err = client
        .stream_chat(
            &ChatRequest::new([Message::user("hi")]),
            &CancelToken::new(),
            |_| {},
        )
        .await
        .unwrap_err();
    assert!(matches!(err, TransportError::TooLarge), "{err:?}");
    let _ = server.await;

    let events = vec![sse_data(
        r#"{"choices":[{"delta":{"content":"this-line-is-too-long"}}]}"#,
    )];
    let (base, server) = serve_sse_once(events).await;
    let options = ProviderOptions {
        sse_limits: SseLimits {
            max_line_bytes: 16,
            max_event_bytes: 256,
        },
        ..ProviderOptions::default()
    };
    let client = openai_client(base, options);
    let err = client
        .stream_chat(
            &ChatRequest::new([Message::user("hi")]),
            &CancelToken::new(),
            |_| {},
        )
        .await
        .unwrap_err();
    assert!(matches!(err, TransportError::Stream(_)), "{err:?}");
    assert!(err.to_string().contains("SSE"), "{err}");
    let _ = server.await;
}

#[tokio::test]
async fn redirects_are_not_followed() {
    let (base, server) = serve_once(
        302,
        &[
            ("location", "http://127.0.0.1:9/evil"),
            ("content-type", "application/json"),
        ],
        b"{}".to_vec(),
    )
    .await;
    let client = openai_client(base, ProviderOptions::default());
    let err = client
        .chat(&ChatRequest::new([Message::user("hi")]))
        .await
        .unwrap_err();
    assert!(
        matches!(err, TransportError::HttpStatus { status: 302 }),
        "{err:?}"
    );
    let captured = server.await.unwrap();
    assert_eq!(captured.target, "/v1/chat/completions");
}
