use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderName, HeaderValue};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use crate::egress::EgressPolicy;
use crate::transport::{TransportError, DEFAULT_TIMEOUT};

pub type WsStream = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Connect to a loopback ws:// endpoint for hermetic local tests.
///
/// Production callers should use [`connect_websocket_with_egress`] with an explicit
/// egress policy; this helper never allows non-loopback hosts.
pub async fn connect_websocket(
    url: &str,
    headers: &[(&str, &str)],
) -> Result<WsStream, TransportError> {
    connect_websocket_with_egress(url, headers, None, &EgressPolicy::for_local_tests()).await
}

/// Connect to a ws:// or wss:// provider endpoint after egress authorization.
pub async fn connect_websocket_with_egress(
    url: &str,
    headers: &[(&str, &str)],
    provider: Option<&str>,
    egress: &EgressPolicy,
) -> Result<WsStream, TransportError> {
    let parsed = reqwest::Url::parse(url).map_err(|e| TransportError::InvalidUrl(e.to_string()))?;
    if !matches!(parsed.scheme(), "ws" | "wss") {
        return Err(TransportError::InvalidUrl(format!(
            "unsupported scheme {}",
            parsed.scheme()
        )));
    }
    egress.authorize_ws(provider, &parsed)?;
    let mut request = parsed
        .as_str()
        .into_client_request()
        .map_err(|e| TransportError::InvalidUrl(e.to_string()))?;
    for (name, value) in headers {
        let header_name = HeaderName::from_bytes(name.as_bytes())
            .map_err(|_| TransportError::InvalidUrl(format!("bad header name {name}")))?;
        let header_value = HeaderValue::from_str(value)
            .map_err(|_| TransportError::InvalidRequest(format!("bad header value for {name}")))?;
        request.headers_mut().insert(header_name, header_value);
    }
    let connected =
        tokio::time::timeout(DEFAULT_TIMEOUT, tokio_tungstenite::connect_async(request))
            .await
            .map_err(|_| TransportError::Timeout)?
            .map_err(|e| TransportError::WebSocket(e.to_string()))?;
    Ok(connected.0)
}
