use serde_json::{json, Value};

/// Per-request caller identity propagated from HTTP authentication into tool
/// calls. The default identity is an unscoped local/master caller.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CallIdentity {
    pub token_id: Option<String>,
    pub token_name: Option<String>,
    pub allowed_apps: Vec<String>,
    /// Element-index/session owner fallback (`token:<id>:<client>`).
    pub owner: Option<String>,
}

impl CallIdentity {
    /// Build a scoped per-client identity; client label is sanitized and
    /// defaults to `"unknown"`, giving owner `token:<id>:<client>`.
    pub fn client(
        token_id: &str,
        token_name: &str,
        allowed_apps: &[String],
        client_label: &str,
    ) -> Self {
        let label = sanitize_label(client_label);
        Self {
            token_id: Some(token_id.to_string()),
            token_name: Some(token_name.to_string()),
            allowed_apps: allowed_apps.to_vec(),
            owner: Some(format!("token:{token_id}:{label}")),
        }
    }

    pub fn is_client_token(&self) -> bool {
        self.token_id.is_some()
    }

    /// Case-insensitive allowlist check; empty allowlists allow nothing.
    pub fn allows_app(&self, app: &str) -> bool {
        let key = app.trim();
        !key.is_empty()
            && self
                .allowed_apps
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(key))
    }
}

fn sanitize_label(raw: &str) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    if clean.is_empty() {
        "unknown".into()
    } else {
        clean
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolResult {
    pub content: String,
    pub structured_content: Option<Value>,
    pub is_error: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolError {
    pub code: &'static str,
    pub message: String,
}

impl ToolError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// Synchronous handler boundary for the shared HTTP/stdio dispatch.
pub trait ToolHandler: Send + Sync {
    fn call(&self, name: &str, _args: &Value) -> Result<ToolResult, ToolError>;

    /// Context-aware dispatch used by HTTP transports carrying a per-client
    /// token identity. Backwards-compatible default ignores the identity.
    fn call_with_identity(
        &self,
        _identity: &CallIdentity,
        name: &str,
        args: &Value,
    ) -> Result<ToolResult, ToolError> {
        self.call(name, args)
    }
}

pub fn dispatch(handler: &dyn ToolHandler, name: &str, args: &Value) -> ToolResult {
    dispatch_with_identity(handler, name, args, &CallIdentity::default())
}

pub fn dispatch_with_identity(
    handler: &dyn ToolHandler,
    name: &str,
    args: &Value,
    identity: &CallIdentity,
) -> ToolResult {
    if !crate::tools::TOOL_NAMES.contains(&name) {
        return error_result("unknown_tool", format!("unknown tool: {name}"));
    }
    match handler.call_with_identity(identity, name, args) {
        Ok(mut result) => {
            if result.content.is_empty() {
                result.content = name.to_string();
            }
            result
        }
        Err(e) => error_result(e.code, e.message),
    }
}

fn error_result(code: &'static str, message: String) -> ToolResult {
    ToolResult {
        content: format!("{code}: {message}"),
        structured_content: Some(json!({"error": {"code": code, "message": message}})),
        is_error: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Echo;
    impl ToolHandler for Echo {
        fn call(&self, name: &str, _args: &Value) -> Result<ToolResult, ToolError> {
            match name {
                "status" => Ok(ToolResult {
                    content: String::new(),
                    structured_content: Some(json!({"ok": true})),
                    is_error: false,
                }),
                "act" => Err(ToolError::new("blocked_readonly", "readonly mode")),
                _ => Ok(ToolResult {
                    content: format!("called {name}"),
                    structured_content: None,
                    is_error: false,
                }),
            }
        }
    }

    #[test]
    fn dispatch_returns_unknown_for_unregistered_and_sets_content() {
        let h = Echo;
        let r = dispatch(&h, "nope", &json!({}));
        assert!(r.is_error);
        assert!(r.content.contains("unknown tool"));
        let r = dispatch(&h, "status", &json!({}));
        assert!(!r.is_error);
        assert_eq!(r.content, "status");
        assert_eq!(r.structured_content.unwrap()["ok"], true);
        let r = dispatch(&h, "act", &json!({}));
        assert!(r.is_error);
        assert!(r.content.contains("blocked_readonly"));
    }
}
