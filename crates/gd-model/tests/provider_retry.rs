mod support;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use gd_model::{
    CancelToken, ChatRequest, FailureKind, Message, ProviderKind, ProviderOptions, RetryPolicy,
    TransportError,
};
use serde_json::json;
use support::*;
use tokio::task::JoinHandle;

async fn serve_sequence(
    responses: Vec<(u16, String)>,
) -> (String, Arc<AtomicUsize>, JoinHandle<()>) {
    let (listener, addr) = bind_local().await;
    let count = Arc::new(AtomicUsize::new(0));
    let counter = count.clone();
    let handle = tokio::spawn(async move {
        for (status, body) in responses {
            let accepted = tokio::time::timeout(Duration::from_secs(1), listener.accept()).await;
            let Ok(Ok((mut stream, _))) = accepted else {
                break;
            };
            counter.fetch_add(1, Ordering::SeqCst);
            let _ = read_request(&mut stream).await;
            let _ = write_response(
                &mut stream,
                status,
                &[("content-type", "application/json")],
                body.as_bytes(),
            )
            .await;
        }
    });
    (format!("http://{addr}"), count, handle)
}

fn client_with_retry(base: String, retry: RetryPolicy) -> gd_model::ProviderClient {
    local_client(
        ProviderKind::OpenAi,
        format!("{base}/v1"),
        "gpt-test",
        "sk-retry",
        ProviderOptions {
            retry,
            request_timeout: Duration::from_secs(1),
            ..ProviderOptions::default()
        },
    )
}

#[tokio::test]
async fn retries_retryable_status_until_success() {
    let ok = json!({
        "choices": [{"message": {"content": "ok"}, "finish_reason": "stop"}],
        "usage": {"prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2}
    });
    let (base, count, server) =
        serve_sequence(vec![(429, "{}".into()), (200, ok.to_string())]).await;
    let client = client_with_retry(
        base,
        RetryPolicy::bounded(3, Duration::ZERO, Duration::ZERO, Duration::from_secs(5)),
    );
    let response = client
        .chat(&ChatRequest::new([Message::user("hi")]))
        .await
        .unwrap();
    assert_eq!(response.text, "ok");
    assert_eq!(count.load(Ordering::SeqCst), 2);
    server.await.unwrap();
}

#[tokio::test]
async fn retry_budget_is_bounded_by_max_attempts() {
    let (base, count, server) = serve_sequence(vec![(503, "{}".into()), (503, "{}".into())]).await;
    let client = client_with_retry(
        base,
        RetryPolicy::bounded(2, Duration::ZERO, Duration::ZERO, Duration::from_secs(5)),
    );
    let err = client
        .chat(&ChatRequest::new([Message::user("hi")]))
        .await
        .unwrap_err();
    assert!(matches!(err, TransportError::HttpStatus { status: 503 }));
    assert_eq!(count.load(Ordering::SeqCst), 2);
    server.await.unwrap();
}

#[tokio::test]
async fn non_retryable_status_is_not_retried() {
    let (base, count, server) = serve_sequence(vec![(
        401,
        r#"{"error":{"message":"unauthorized"}}"#.into(),
    )])
    .await;
    let client = client_with_retry(
        base,
        RetryPolicy::bounded(3, Duration::ZERO, Duration::ZERO, Duration::from_secs(5)),
    );
    let err = client
        .chat(&ChatRequest::new([Message::user("hi")]))
        .await
        .unwrap_err();
    assert!(matches!(err, TransportError::HttpStatus { status: 401 }));
    assert_eq!(err.failure_kind(), FailureKind::Key);
    assert_eq!(count.load(Ordering::SeqCst), 1);
    server.await.unwrap();
}

#[tokio::test]
async fn cancel_during_backoff_returns_cancelled() {
    let (listener, addr) = bind_local().await;
    let (responded_tx, responded_rx) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let _ = read_request(&mut stream).await;
        let _ = write_response(&mut stream, 429, &[], b"{}").await;
        let _ = responded_tx.send(());
    });
    let client = client_with_retry(
        format!("http://{addr}"),
        RetryPolicy::bounded(
            3,
            Duration::from_secs(5),
            Duration::from_secs(5),
            Duration::from_secs(60),
        ),
    );
    let cancel = CancelToken::new();
    let token = cancel.clone();
    let task = tokio::spawn(async move {
        client
            .chat_with_cancel(&ChatRequest::new([Message::user("hi")]), &token)
            .await
    });
    responded_rx.await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    cancel.cancel();
    let result = tokio::time::timeout(Duration::from_secs(1), task)
        .await
        .expect("cancelled promptly")
        .expect("task joins");
    assert!(
        matches!(result, Err(TransportError::Cancelled)),
        "{result:?}"
    );
    server.await.unwrap();
}
