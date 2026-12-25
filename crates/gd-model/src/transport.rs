//! Real provider transport: HTTP/SSE via reqwest+rustls and WebSocket via tokio-tungstenite.

use std::time::Duration;

use futures_util::StreamExt;
use serde_json::Value;
use thiserror::Error;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderName, HeaderValue};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use crate::failure::{classify_message, classify_status, FailureKind};
use crate::provider::{provider_event_from_sse, ProviderEvent};
use crate::sse::{SseError, SseParser};

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);
pub const DEFAULT_MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum TransportError {
    #[error("invalid url: {0}")]
    InvalidUrl(String),
    #[error("http error: {0}")]
    Http(String),
    #[error("http status {status}")]
    HttpStatus { status: u16 },
    #[error("stream error: {0}")]
    Stream(String),
    #[error("response too large")]
    TooLarge,
    #[error("websocket error: {0}")]
    WebSocket(String),
}

impl TransportError {
    pub fn failure_kind(&self) -> FailureKind {
        match self {
            TransportError::HttpStatus { status } => classify_status(*status),
            TransportError::TooLarge => FailureKind::Error,
            other => classify_message(&other.to_string()),
        }
    }
}

impl From<SseError> for TransportError {
    fn from(e: SseError) -> Self {
        TransportError::Stream(e.to_string())
    }
}

pub struct HttpProviderClient {
    client: reqwest::Client,
    max_bytes: usize,
}

impl HttpProviderClient {
    pub fn new(timeout: Duration) -> Result<Self, TransportError> {
        let connect = timeout.min(Duration::from_secs(10));
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .connect_timeout(connect)
            .build()
            .map_err(|e| TransportError::Http(e.to_string()))?;
        Ok(Self {
            client,
            max_bytes: DEFAULT_MAX_RESPONSE_BYTES,
        })
    }

    pub fn with_max_bytes(mut self, max_bytes: usize) -> Self {
        self.max_bytes = max_bytes;
        self
    }

    /// POST a JSON request and return mapped SSE provider events (no implicit Done).
    pub async fn post_sse(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &Value,
    ) -> Result<Vec<ProviderEvent>, TransportError> {
        let parsed =
            reqwest::Url::parse(url).map_err(|e| TransportError::InvalidUrl(e.to_string()))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(TransportError::InvalidUrl(format!(
                "unsupported scheme {}",
                parsed.scheme()
            )));
        }
        let mut req = self.client.post(parsed).json(body);
        for (k, v) in headers {
            let name = HeaderName::from_bytes(k.as_bytes())
                .map_err(|e| TransportError::InvalidUrl(format!("bad header {k}: {e}")))?;
            let value = HeaderValue::from_str(v)
                .map_err(|e| TransportError::InvalidUrl(format!("bad header {k}: {e}")))?;
            req = req.header(name, value);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| TransportError::Http(e.to_string()))?;
        let status = resp.status();
        if !status.is_success() {
            return Err(TransportError::HttpStatus {
                status: status.as_u16(),
            });
        }
        let mut stream = resp.bytes_stream();
        let mut parser = SseParser::default();
        let mut events = Vec::new();
        let mut total = 0usize;
        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| TransportError::Http(e.to_string()))?;
            total = total.saturating_add(bytes.len());
            if total > self.max_bytes {
                return Err(TransportError::TooLarge);
            }
            for event in parser.feed(&bytes)? {
                if let Some(ev) = provider_event_from_sse(&event) {
                    events.push(ev);
                }
            }
        }
        for event in parser.flush()? {
            if let Some(ev) = provider_event_from_sse(&event) {
                events.push(ev);
            }
        }
        Ok(events)
    }
}

pub type WsStream = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Connect to a ws:// or wss:// provider endpoint with optional headers.
pub async fn connect_websocket(
    url: &str,
    headers: &[(&str, &str)],
) -> Result<WsStream, TransportError> {
    let parsed = reqwest::Url::parse(url).map_err(|e| TransportError::InvalidUrl(e.to_string()))?;
    if !matches!(parsed.scheme(), "ws" | "wss") {
        return Err(TransportError::InvalidUrl(format!(
            "unsupported scheme {}",
            parsed.scheme()
        )));
    }
    let mut request = parsed
        .as_str()
        .into_client_request()
        .map_err(|e| TransportError::InvalidUrl(e.to_string()))?;
    for (k, v) in headers {
        let name = HeaderName::from_bytes(k.as_bytes())
            .map_err(|e| TransportError::InvalidUrl(format!("bad header {k}: {e}")))?;
        let value = HeaderValue::from_str(v)
            .map_err(|e| TransportError::InvalidUrl(format!("bad header {k}: {e}")))?;
        request.headers_mut().insert(name, value);
    }
    let (stream, _) = tokio_tungstenite::connect_async(request)
        .await
        .map_err(|e| TransportError::WebSocket(e.to_string()))?;
    Ok(stream)
}
