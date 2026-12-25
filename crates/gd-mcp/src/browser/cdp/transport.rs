//! CDP websocket transport boundary + real loopback tokio-tungstenite transport.
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use gd_model::egress::EgressPolicy;
use gd_model::transport::{connect_websocket_with_egress, TransportError, WsStream};
use tokio_tungstenite::tungstenite::Message;

use crate::browser::error::BrowserError;

use super::http_get::CdpTimeouts;
use super::loopback::validate_devtools_ws_url;

/// Injectable CDP message transport (real websocket or test fake).
pub trait CdpTransport {
    fn send(&mut self, message: &str) -> Result<(), BrowserError>;
    fn recv(&mut self, timeout: Duration) -> Result<String, BrowserError>;
    fn close(&mut self);
}

/// Real loopback `ws://` transport backed by `gd_model` egress-checked websocket.
pub struct WsCdpTransport {
    runtime: tokio::runtime::Runtime,
    stream: WsStream,
    io_timeout: Duration,
}

impl std::fmt::Debug for WsCdpTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WsCdpTransport")
            .field("io_timeout", &self.io_timeout)
            .finish_non_exhaustive()
    }
}

impl WsCdpTransport {
    pub fn connect(url: &str, timeouts: &CdpTimeouts) -> Result<Self, BrowserError> {
        let validated = validate_devtools_ws_url(url)?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| {
                BrowserError::new(
                    "cdp_unavailable",
                    format!("cannot start CDP runtime: {error}"),
                )
            })?;
        let connect_timeout = timeouts.connect.max(Duration::from_millis(1));
        let stream = runtime.block_on(async {
            match tokio::time::timeout(
                connect_timeout,
                connect_websocket_with_egress(
                    &validated,
                    &[],
                    None,
                    &EgressPolicy::for_local_tests(),
                ),
            )
            .await
            {
                Ok(Ok(stream)) => Ok(stream),
                Ok(Err(error)) => Err(map_transport_error(error)),
                Err(_) => Err(BrowserError::new(
                    "cdp_timeout",
                    "CDP websocket connection timed out",
                )),
            }
        })?;
        Ok(Self {
            runtime,
            stream,
            io_timeout: timeouts.read.max(Duration::from_millis(1)),
        })
    }
}

impl CdpTransport for WsCdpTransport {
    fn send(&mut self, message: &str) -> Result<(), BrowserError> {
        let timeout = self.io_timeout;
        let result = self.runtime.block_on(async {
            tokio::time::timeout(timeout, self.stream.send(Message::text(message))).await
        });
        match result {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => Err(BrowserError::new(
                "cdp_unavailable",
                format!("CDP websocket send failed: {error}"),
            )),
            Err(_) => Err(BrowserError::new(
                "cdp_timeout",
                "CDP websocket send timed out",
            )),
        }
    }

    fn recv(&mut self, timeout: Duration) -> Result<String, BrowserError> {
        let deadline = Instant::now() + timeout.max(Duration::from_millis(1));
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(BrowserError::new("cdp_timeout", "CDP response timed out"));
            }
            let next = self
                .runtime
                .block_on(async { tokio::time::timeout(remaining, self.stream.next()).await });
            match next {
                Err(_) => {
                    return Err(BrowserError::new("cdp_timeout", "CDP response timed out"));
                }
                Ok(None) => {
                    return Err(BrowserError::new("cdp_unavailable", "CDP websocket closed"));
                }
                Ok(Some(Err(error))) => {
                    return Err(BrowserError::new(
                        "cdp_unavailable",
                        format!("CDP websocket error: {error}"),
                    ));
                }
                Ok(Some(Ok(Message::Text(text)))) => return Ok(text.as_str().to_string()),
                Ok(Some(Ok(Message::Binary(bytes)))) => {
                    return String::from_utf8(bytes.to_vec()).map_err(|_| {
                        BrowserError::new("cdp_invalid_response", "CDP frame is not UTF-8")
                    });
                }
                Ok(Some(Ok(Message::Ping(payload)))) => {
                    let timeout = self.io_timeout;
                    let _ = self.runtime.block_on(async {
                        tokio::time::timeout(timeout, self.stream.send(Message::Pong(payload)))
                            .await
                    });
                }
                Ok(Some(Ok(Message::Pong(_)))) | Ok(Some(Ok(Message::Frame(_)))) => {}
                Ok(Some(Ok(Message::Close(_)))) => {
                    return Err(BrowserError::new("cdp_unavailable", "CDP websocket closed"));
                }
            }
        }
    }

    fn close(&mut self) {
        let _ = self
            .runtime
            .block_on(async { self.stream.close(None).await });
    }
}

fn map_transport_error(error: TransportError) -> BrowserError {
    match error {
        TransportError::Timeout => BrowserError::new("cdp_timeout", "CDP connection timed out"),
        TransportError::EgressDenied(_) => BrowserError::new(
            "cdp_loopback_required",
            "CDP websocket is restricted to loopback endpoints",
        ),
        TransportError::InvalidUrl(_) => {
            BrowserError::new("cdp_invalid_url", "invalid CDP websocket URL")
        }
        other => BrowserError::new(
            "cdp_unavailable",
            format!(
                "CDP connection failed: {}",
                other.to_string().chars().take(160).collect::<String>()
            ),
        ),
    }
}
