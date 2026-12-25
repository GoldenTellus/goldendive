//! Real provider transport: HTTP/JSON/SSE via reqwest+rustls and WebSocket via tokio-tungstenite.
//!
//! All requests are checked against an [`EgressPolicy`] before they are sent; redirects are
//! disabled so an approved host cannot bounce traffic to an unapproved one. Timeouts,
//! cancellation, bounded response sizes, bounded SSE buffers and optional retry/backoff are
//! configured through [`HttpClientConfig`].

use std::time::Duration;

use reqwest::header::{HeaderName, HeaderValue};
use serde_json::Value;

use crate::cancel::CancelToken;
use crate::egress::EgressPolicy;
use crate::provider::{provider_event_from_sse, ProviderEvent};
use crate::retry::RetryPolicy;
use crate::sse::{SseEvent, SseLimits};

pub use crate::transport_config::{
    HttpClientConfig, StreamControl, DEFAULT_CONNECT_TIMEOUT, DEFAULT_MAX_RESPONSE_BYTES,
    DEFAULT_READ_TIMEOUT, DEFAULT_TIMEOUT,
};
pub use crate::transport_error::TransportError;
pub use crate::transport_ws::{connect_websocket, connect_websocket_with_egress, WsStream};

pub struct HttpProviderClient {
    pub(crate) client: reqwest::Client,
    pub(crate) cfg: HttpClientConfig,
}

impl HttpProviderClient {
    pub fn new(timeout: Duration) -> Result<Self, TransportError> {
        let cfg = HttpClientConfig {
            request_timeout: timeout,
            connect_timeout: timeout.min(DEFAULT_CONNECT_TIMEOUT),
            read_timeout: timeout,
            ..HttpClientConfig::default()
        };
        Self::with_config(cfg)
    }

    /// Local loopback-only client for hermetic tests (non-loopback hosts are denied).
    pub fn for_local_tests(timeout: Duration) -> Result<Self, TransportError> {
        Ok(Self::new(timeout)?.with_egress(EgressPolicy::for_local_tests()))
    }

    pub fn with_config(cfg: HttpClientConfig) -> Result<Self, TransportError> {
        let client = reqwest::Client::builder()
            .connect_timeout(cfg.connect_timeout)
            .read_timeout(cfg.read_timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| TransportError::Http(e.without_url().to_string()))?;
        Ok(Self { client, cfg })
    }

    pub fn with_egress(mut self, egress: EgressPolicy) -> Self {
        self.cfg.egress = egress;
        self
    }

    pub fn with_provider(mut self, provider: impl Into<String>) -> Self {
        self.cfg.provider = Some(provider.into());
        self
    }

    pub fn with_max_bytes(mut self, max_bytes: usize) -> Self {
        self.cfg.max_response_bytes = max_bytes;
        self
    }

    pub fn with_retry(mut self, retry: RetryPolicy) -> Self {
        self.cfg.retry = retry;
        self
    }

    pub fn with_sse_limits(mut self, limits: SseLimits) -> Self {
        self.cfg.sse_limits = limits;
        self
    }

    pub fn config(&self) -> &HttpClientConfig {
        &self.cfg
    }

    /// Parse and authorize an HTTP(S) URL against the configured egress policy.
    pub fn authorize_http_url(&self, url: &str) -> Result<reqwest::Url, TransportError> {
        let parsed =
            reqwest::Url::parse(url).map_err(|e| TransportError::InvalidUrl(e.to_string()))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(TransportError::InvalidUrl(format!(
                "unsupported scheme {}",
                parsed.scheme()
            )));
        }
        self.cfg
            .egress
            .authorize_http(self.cfg.provider.as_deref(), &parsed)?;
        Ok(parsed)
    }

    pub(crate) fn build_request(
        &self,
        url: &reqwest::Url,
        headers: &[(&str, &str)],
        body: &Value,
    ) -> Result<reqwest::RequestBuilder, TransportError> {
        let mut req = self.client.post(url.clone()).json(body);
        for (name, value) in headers {
            let header_name = HeaderName::from_bytes(name.as_bytes())
                .map_err(|_| TransportError::InvalidUrl(format!("bad header name {name}")))?;
            let header_value = HeaderValue::from_str(value).map_err(|_| {
                TransportError::InvalidRequest(format!("bad header value for {name}"))
            })?;
            req = req.header(header_name, header_value);
        }
        Ok(req)
    }

    /// POST JSON and return the decoded JSON response, bounded by the response size limit.
    pub async fn post_json(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &Value,
    ) -> Result<Value, TransportError> {
        let cancel = CancelToken::new();
        self.post_json_cancellable(url, headers, body, &cancel)
            .await
    }

    pub async fn post_json_cancellable(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &Value,
        cancel: &CancelToken,
    ) -> Result<Value, TransportError> {
        crate::transport_stream::post_json(self, url, headers, body, cancel).await
    }

    /// POST JSON and collect mapped SSE provider events (no implicit Done).
    pub async fn post_sse(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &Value,
    ) -> Result<Vec<ProviderEvent>, TransportError> {
        let cancel = CancelToken::new();
        let mut events = Vec::new();
        self.stream_sse_cancellable(url, headers, body, &cancel, |event| {
            if let Some(mapped) = provider_event_from_sse(&event) {
                events.push(mapped);
            }
            Ok(StreamControl::Continue)
        })
        .await?;
        Ok(events)
    }

    /// POST JSON and stream parsed SSE events to `on_event` (fresh cancellation token).
    pub async fn stream_sse<F>(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &Value,
        on_event: F,
    ) -> Result<(), TransportError>
    where
        F: FnMut(SseEvent) -> Result<StreamControl, TransportError>,
    {
        let cancel = CancelToken::new();
        self.stream_sse_cancellable(url, headers, body, &cancel, on_event)
            .await
    }

    pub async fn stream_sse_cancellable<F>(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &Value,
        cancel: &CancelToken,
        on_event: F,
    ) -> Result<(), TransportError>
    where
        F: FnMut(SseEvent) -> Result<StreamControl, TransportError>,
    {
        crate::transport_stream::stream_sse(self, url, headers, body, cancel, on_event).await
    }
}

impl std::fmt::Debug for HttpProviderClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpProviderClient")
            .field("config", &self.cfg)
            .finish()
    }
}
