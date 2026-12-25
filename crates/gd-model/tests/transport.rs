use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use gd_model::transport::{connect_websocket, HttpProviderClient, TransportError, DEFAULT_TIMEOUT};
use gd_model::{FailureKind, ProviderEvent};
use serde_json::json;
use tokio_tungstenite::tungstenite::Message;

fn serve_once(
    status: &str,
    content_type: &str,
    body: &'static str,
) -> (String, thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let status = status.to_string();
    let content_type = content_type.to_string();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut req = String::new();
        let mut content_length = 0usize;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap() == 0 {
                break;
            }
            if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                content_length = v.trim().parse().unwrap_or(0);
            }
            req.push_str(&line);
            if line == "\r\n" || line == "\n" {
                break;
            }
        }
        let mut body_read = vec![0u8; content_length];
        let _ = reader.read_exact(&mut body_read);
        req.push_str(&String::from_utf8_lossy(&body_read));
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes()).unwrap();
        stream.flush().unwrap();
        req
    });
    (format!("http://{addr}/v1/chat"), handle)
}

#[tokio::test]
async fn post_sse_streams_events_and_sends_headers_body() {
    let body = "data: hel\n\ndata: lo\n\ndata: [DONE]\n\n";
    let (url, server) = serve_once("200 OK", "text/event-stream", body);
    let client = HttpProviderClient::for_local_tests(Duration::from_secs(5)).unwrap();
    let events = client
        .post_sse(
            &url,
            &[("x-test", "1")],
            &json!({"stream": true, "prompt": "hi"}),
        )
        .await
        .unwrap();
    assert_eq!(
        events,
        vec![
            ProviderEvent::Delta("hel".into()),
            ProviderEvent::Delta("lo".into()),
            ProviderEvent::Done
        ]
    );
    let req = server.join().unwrap();
    assert!(req.starts_with("POST /v1/chat HTTP/1.1"), "{req}");
    assert!(req.to_ascii_lowercase().contains("x-test: 1"), "{req}");
    assert!(req.contains("\"stream\":true"), "{req}");
    assert_eq!(DEFAULT_TIMEOUT, Duration::from_secs(60));
}

#[tokio::test]
async fn classifies_status_and_rejects_bad_url_or_oversized_body() {
    let (url, server) = serve_once("429 Too Many Requests", "application/json", "{}");
    let client = HttpProviderClient::for_local_tests(Duration::from_secs(5)).unwrap();
    let err = client.post_sse(&url, &[], &json!({})).await.unwrap_err();
    assert!(matches!(err, TransportError::HttpStatus { status: 429 }));
    assert_eq!(err.failure_kind(), FailureKind::Busy);
    let _ = server.join();

    let err = client
        .post_sse("ftp://example.test/x", &[], &json!({}))
        .await
        .unwrap_err();
    assert!(matches!(err, TransportError::InvalidUrl(_)));

    let body = "data: too-long-payload-here\n\n";
    let (url, server) = serve_once("200 OK", "text/event-stream", body);
    let tiny = HttpProviderClient::for_local_tests(Duration::from_secs(5))
        .unwrap()
        .with_max_bytes(8);
    let err = tiny.post_sse(&url, &[], &json!({})).await.unwrap_err();
    assert!(matches!(err, TransportError::TooLarge));
    let _ = server.join();
}

#[tokio::test]
async fn websocket_connects_sends_and_receives() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        if let Some(Ok(Message::Text(text))) = ws.next().await {
            ws.send(Message::Text(text)).await.unwrap();
        }
    });
    let mut client = connect_websocket(&format!("ws://{addr}/realtime"), &[("x-test", "1")])
        .await
        .unwrap();
    client.send(Message::Text("hello".into())).await.unwrap();
    let msg = client.next().await.unwrap().unwrap();
    assert_eq!(msg.into_text().unwrap(), "hello");
    server.await.unwrap();
    assert!(matches!(
        connect_websocket("https://example.test/ws", &[]).await,
        Err(TransportError::InvalidUrl(_))
    ));
}
