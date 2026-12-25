//! Helper-backed runtime adapter exposing only the MCP-safe read-only subset
//! of the native helper protocol (C-01: mode/mirror/screenshot/inspect_windows/
//! synth_click and all mutating helper ops are refused for MCP callers).
use std::sync::atomic::{AtomicU64, Ordering};

use gd_platform::{HelperReply, HelperRequest, PlatformError};
use serde_json::{json, Map, Value};

use crate::registry::ToolError;
use crate::runtime::{ObserveRequest, RuntimeBackend};

/// Helper commands that MCP callers must never reach (scope C-01).
pub const MCP_DENIED_HELPER_OPS: &[&str] = &[
    "mode",
    "mirror",
    "screenshot",
    "inspect_windows",
    "synth_click",
];

/// Read-only helper ops exposed to MCP (status/observe/frame reads).
pub const MCP_READONLY_HELPER_OPS: &[&str] = &[
    "ping",
    "health",
    "ax",
    "query",
    "element",
    "frame",
    "hash",
    "windows",
    "window",
    "pid",
    "ax.directory",
    "ax.directory.local",
    "ax.directory.window",
    "ax.query",
    "ax.controls",
    "ax.controls.table",
];

pub fn is_helper_op_allowed_for_mcp(op: &str) -> bool {
    !MCP_DENIED_HELPER_OPS.contains(&op) && MCP_READONLY_HELPER_OPS.contains(&op)
}

/// Synchronous helper request channel (real socket client or test fake).
pub trait HelperCall: Send + Sync {
    fn call(&self, request: HelperRequest) -> Result<HelperReply, PlatformError>;
}

impl<F> HelperCall for F
where
    F: Fn(HelperRequest) -> Result<HelperReply, PlatformError> + Send + Sync,
{
    fn call(&self, request: HelperRequest) -> Result<HelperReply, PlatformError> {
        self(request)
    }
}

pub struct HelperBackend<C: HelperCall> {
    channel: C,
    next_id: AtomicU64,
}

impl<C: HelperCall> HelperBackend<C> {
    pub fn new(channel: C) -> Self {
        Self {
            channel,
            next_id: AtomicU64::new(1),
        }
    }

    pub fn channel(&self) -> &C {
        &self.channel
    }

    fn request(&self, op: &str, args: Map<String, Value>) -> Result<Map<String, Value>, ToolError> {
        if !is_helper_op_allowed_for_mcp(op) {
            return Err(ToolError::new(
                "helper_denied",
                format!("helper op '{op}' is not exposed to MCP"),
            ));
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut request = HelperRequest::new(id, op);
        request.args = args;
        let reply = self
            .channel
            .call(request)
            .map_err(|error| platform_error(&error))?;
        if reply.id != id {
            return Err(ToolError::new(
                "helper_protocol",
                "helper reply id does not match request",
            ));
        }
        if !reply.ok {
            return Err(helper_error(&reply));
        }
        Ok(reply.payload)
    }
}

impl<C: HelperCall> RuntimeBackend for HelperBackend<C> {
    fn status(&self) -> Result<Value, ToolError> {
        let payload = self.request("health", Map::new())?;
        Ok(json!({
            "source": "helper",
            "readiness": "healthy",
            "helper": Value::Object(payload),
        }))
    }

    fn observe(&self, request: ObserveRequest) -> Result<Value, ToolError> {
        if request.screenshot {
            return Err(ToolError::new(
                "unsupported",
                "screenshot requires the runtime media path; helper screenshot op is not exposed to MCP",
            ));
        }
        if request.ocr {
            return Err(ToolError::new(
                "unsupported",
                "ocr requires the runtime vision path",
            ));
        }
        let mut args = Map::new();
        args.insert("app".into(), json!(request.app));
        if let Some(width) = request.max_width {
            args.insert("max_width".into(), json!(width));
        }
        let mut payload = self.request("ax", args)?;
        payload.insert("app".into(), json!(request.app));
        Ok(Value::Object(payload))
    }

    fn set_mode(&self, _mode: gd_protocol::Mode) -> Result<Value, ToolError> {
        Err(ToolError::new(
            "helper_denied",
            "helper op 'mode' is not exposed to MCP",
        ))
    }
}

fn platform_error(error: &PlatformError) -> ToolError {
    let (code, message) = match error {
        PlatformError::Io(message) => ("helper_io", message.as_str()),
        PlatformError::Protocol(message) => ("helper_protocol", message.as_str()),
        PlatformError::Auth(message) => ("helper_auth_failed", message.as_str()),
        PlatformError::Timeout => ("helper_timeout", "helper request timed out"),
    };
    ToolError::new(code, sanitize(message))
}

fn helper_error(reply: &HelperReply) -> ToolError {
    let code = match reply.code.as_deref() {
        Some("auth_failed") => "helper_auth_failed",
        Some("timeout") => "helper_timeout",
        Some("permission") => "helper_permission",
        Some("needs_focus") => "helper_needs_focus",
        Some("unsupported") => "helper_unsupported",
        Some("denied") => "helper_denied",
        Some("busy") => "helper_busy",
        Some("stale") => "helper_stale",
        Some("not_found") => "helper_not_found",
        Some("ambiguous") => "helper_ambiguous",
        Some("invalid_args") => "invalid_args",
        Some("screen_locked") => "helper_screen_locked",
        Some("failed") => "helper_failed",
        Some("protocol") => "helper_protocol",
        _ => "helper_error",
    };
    let message = reply
        .error
        .as_deref()
        .or(reply.code.as_deref())
        .unwrap_or("helper request failed");
    ToolError::new(code, sanitize(message))
}

fn sanitize(message: &str) -> String {
    message
        .chars()
        .filter(|c| !c.is_control())
        .take(256)
        .collect()
}
