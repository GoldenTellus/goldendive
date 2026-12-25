//! Browser route decisions, action outcomes and shared routing helpers.
use serde_json::{json, Value};

use super::cdp::{CdpTarget, DevtoolsEndpoint};
use super::config::{BrowserId, BrowserSource};
use super::error::BrowserError;

/// Policy/route resolution result for a browser action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteDecision {
    /// Use loopback CDP against this validated DevTools endpoint.
    Cdp { endpoint: DevtoolsEndpoint },
    /// Browser control is off/unconfigured; caller should fall back to native.
    FallbackNative { code: &'static str, message: String },
}

/// Inputs common to browser actions.
#[derive(Debug, Clone)]
pub struct BrowserRequest<'a> {
    pub browser: BrowserId,
    pub source: BrowserSource,
    pub owner: &'a str,
    pub endpoint: Option<&'a str>,
    pub target: Option<&'a str>,
    pub app: Option<&'a str>,
}

/// Result of a browser action: executed over CDP or fallback to native.
#[derive(Debug, Clone, PartialEq)]
pub enum BrowserOutcome {
    Executed {
        action: &'static str,
        result: Value,
        target_id: Option<String>,
        lease: Option<Value>,
    },
    FallbackNative {
        action: &'static str,
        code: &'static str,
        message: String,
    },
}

impl BrowserOutcome {
    pub fn to_json(&self) -> Value {
        match self {
            Self::Executed {
                action,
                result,
                target_id,
                lease,
            } => json!({
                "summary": format!("browser {action} executed via CDP"),
                "route": "cdp",
                "action": action,
                "result": result,
                "target_id": target_id,
                "lease": lease,
            }),
            Self::FallbackNative {
                action,
                code,
                message,
            } => json!({
                "summary": format!("browser {action}: native fallback ({code})"),
                "route": "native",
                "action": action,
                "fallback": {"code": code, "message": message},
            }),
        }
    }
}

/// Whether an error code means CDP is unavailable and native fallback is safe.
/// Policy/security/lease/protocol refusals are never fallback-eligible.
pub fn is_fallback_eligible(code: &str) -> bool {
    matches!(code, "cdp_unavailable" | "cdp_no_target" | "cdp_timeout")
}

pub(crate) fn fallback(
    action: &'static str,
    code: &'static str,
    message: String,
) -> BrowserOutcome {
    BrowserOutcome::FallbackNative {
        action,
        code,
        message,
    }
}

pub(crate) fn select_target<'a>(
    targets: &'a [CdpTarget],
    requested: Option<&str>,
) -> Result<&'a CdpTarget, BrowserError> {
    match requested.map(str::trim).filter(|id| !id.is_empty()) {
        Some(id) => targets
            .iter()
            .find(|target| target.id == id)
            .ok_or_else(|| {
                BrowserError::new("cdp_no_target", "requested page target was not found")
            }),
        None => targets
            .first()
            .ok_or_else(|| BrowserError::new("cdp_no_target", "no page target is available")),
    }
}
