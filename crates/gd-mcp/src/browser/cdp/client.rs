//! Minimal CDP JSON-RPC client over an injectable [`CdpTransport`].
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::browser::error::BrowserError;

use super::http_get::CdpTimeouts;
use super::transport::{CdpTransport, WsCdpTransport};

/// Maximum accepted CDP frame size (requests and responses).
pub const MAX_CDP_FRAME_BYTES: usize = 1024 * 1024;
const MAX_EVENT_SKIP: usize = 64;

/// JSON-RPC CDP client: `Page.enable`, `Runtime.enable` and a fixed-template
/// `evaluate` helper. Arbitrary JavaScript is never exposed to MCP callers.
pub struct CdpClient {
    transport: Box<dyn CdpTransport>,
    next_id: u64,
    timeouts: CdpTimeouts,
}

impl std::fmt::Debug for CdpClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CdpClient")
            .field("next_id", &self.next_id)
            .field("timeouts", &self.timeouts)
            .finish_non_exhaustive()
    }
}

impl CdpClient {
    pub fn new(transport: Box<dyn CdpTransport>, timeouts: CdpTimeouts) -> Self {
        Self {
            transport,
            next_id: 1,
            timeouts,
        }
    }

    /// Connect to a validated loopback `ws://` page debugger URL.
    pub fn connect(ws_url: &str, timeouts: CdpTimeouts) -> Result<Self, BrowserError> {
        let transport = WsCdpTransport::connect(ws_url, &timeouts)?;
        Ok(Self::new(Box::new(transport), timeouts))
    }

    /// Send one CDP command and wait for its matching response (events skipped).
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, BrowserError> {
        if method.is_empty()
            || method.len() > 128
            || !method
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.')
        {
            return Err(BrowserError::new(
                "cdp_protocol_error",
                "invalid CDP method name",
            ));
        }
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let request = json!({"id": id, "method": method, "params": params});
        let text = serde_json::to_string(&request)
            .map_err(|_| BrowserError::new("cdp_protocol_error", "cannot serialize CDP request"))?;
        if text.len() > MAX_CDP_FRAME_BYTES {
            return Err(BrowserError::new(
                "cdp_response_too_large",
                "CDP request exceeds the frame size limit",
            ));
        }
        self.transport.send(&text)?;
        let deadline = Instant::now() + self.timeouts.overall.max(Duration::from_millis(1));
        for _ in 0..=MAX_EVENT_SKIP {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(timeout_error(method));
            }
            let wait = self
                .timeouts
                .read
                .max(Duration::from_millis(1))
                .min(remaining);
            let raw = self.transport.recv(wait)?;
            if raw.len() > MAX_CDP_FRAME_BYTES {
                return Err(BrowserError::new(
                    "cdp_response_too_large",
                    "CDP frame exceeds the size limit",
                ));
            }
            let value: Value = serde_json::from_str(&raw).map_err(|_| {
                BrowserError::new("cdp_invalid_response", "CDP frame is not valid JSON")
            })?;
            let Some(object) = value.as_object() else {
                return Err(BrowserError::new(
                    "cdp_invalid_response",
                    "CDP frame must be a JSON object",
                ));
            };
            if object.get("id").and_then(Value::as_u64) != Some(id) {
                // CDP event (or unrelated frame): keep waiting for our response.
                continue;
            }
            if let Some(error) = object.get("error") {
                let code = error
                    .get("code")
                    .and_then(Value::as_i64)
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "?".to_string());
                let message = error
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("CDP command failed");
                return Err(BrowserError::new(
                    "cdp_protocol_error",
                    format!("CDP {method} failed ({code}): {message}"),
                ));
            }
            return Ok(object.get("result").cloned().unwrap_or(Value::Null));
        }
        Err(BrowserError::new(
            "cdp_protocol_error",
            "too many CDP events without a matching response",
        ))
    }

    /// Enable the Page and Runtime domains for this page session.
    pub fn enable(&mut self) -> Result<(), BrowserError> {
        self.call("Page.enable", json!({}))?;
        self.call("Runtime.enable", json!({}))?;
        Ok(())
    }

    /// Evaluate a fixed internal action template and return its JSON value.
    /// Only browser action templates generated by this crate call this method.
    pub fn evaluate(&mut self, expression: &str) -> Result<Value, BrowserError> {
        let result = self.call(
            "Runtime.evaluate",
            json!({
                "expression": expression,
                "returnByValue": true,
                "awaitPromise": false,
                "userGesture": false,
            }),
        )?;
        if let Some(details) = result.get("exceptionDetails") {
            let text = details
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("evaluation failed");
            return Err(BrowserError::new(
                "browser_action_failed",
                format!("CDP evaluation failed: {text}"),
            ));
        }
        Ok(result
            .get("result")
            .and_then(|inner| inner.get("value"))
            .cloned()
            .unwrap_or(Value::Null))
    }
}

fn timeout_error(method: &str) -> BrowserError {
    BrowserError::new("cdp_timeout", format!("CDP {method} timed out"))
}
