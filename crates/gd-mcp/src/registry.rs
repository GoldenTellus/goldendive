use serde_json::{json, Value};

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
}

pub fn dispatch(handler: &dyn ToolHandler, name: &str, args: &Value) -> ToolResult {
    if !crate::tools::TOOL_NAMES.contains(&name) {
        return error_result("unknown_tool", format!("unknown tool: {name}"));
    }
    match handler.call(name, args) {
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
