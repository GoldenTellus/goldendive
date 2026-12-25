//! Runtime backend boundary for real MCP tool handlers.
//!
//! A backend wraps the live executor/agent/task runtime. Methods default to a
//! structured `capability_unavailable` error so a partially wired runtime never
//! reports a fake success.
use gd_core::{ActionPlan, PlanGroup};
use gd_discovery::ActionSpec;
use gd_protocol::Mode;
use serde_json::Value;

use crate::registry::{ToolError, ToolResult};

pub fn unavailable(tool: &str) -> ToolError {
    ToolError::new(
        "capability_unavailable",
        format!("{tool} is not wired to a runtime backend"),
    )
}

pub fn ok_result(content: impl Into<String>, structured: Value) -> ToolResult {
    ToolResult {
        content: content.into(),
        structured_content: Some(structured),
        is_error: false,
    }
}

pub fn backend_result(tool: &str, value: Value) -> ToolResult {
    let content = value
        .get("summary")
        .or_else(|| value.get("text"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| format!("{tool} completed"));
    ToolResult {
        content,
        structured_content: Some(value),
        is_error: false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObserveRequest {
    pub app: String,
    pub screenshot: bool,
    pub ocr: bool,
    pub max_width: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActRequest {
    pub app: String,
    pub plan: ActionPlan,
    /// Original tool arguments (preserves upstream step shapes for execution).
    pub raw: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskRequest {
    pub text: String,
    pub mode: Mode,
    pub provider: Option<String>,
    pub decider: Option<String>,
}

/// Execution surface backed by `gd-core` executors / helper / agent runtime.
pub trait RuntimeBackend: Send + Sync {
    fn status(&self) -> Result<Value, ToolError> {
        Err(unavailable("status"))
    }
    fn observe(&self, _request: ObserveRequest) -> Result<Value, ToolError> {
        Err(unavailable("observe"))
    }
    fn act(&self, _request: ActRequest) -> Result<Value, ToolError> {
        Err(unavailable("act"))
    }
    fn act_together(&self, _group: PlanGroup, _raw: Value) -> Result<Value, ToolError> {
        Err(unavailable("act_together"))
    }
    fn point(&self, _instruction: &str) -> Result<Value, ToolError> {
        Err(unavailable("point"))
    }
    fn run_task(&self, _request: TaskRequest) -> Result<Value, ToolError> {
        Err(unavailable("run_task"))
    }
    fn task_status(&self, _id: &str) -> Result<Value, ToolError> {
        Err(unavailable("task_status"))
    }
    fn wait_task(&self, _id: &str, _timeout_s: Option<f64>) -> Result<Value, ToolError> {
        Err(unavailable("wait_task"))
    }
    fn tasks(&self) -> Result<Value, ToolError> {
        Err(unavailable("tasks"))
    }
    fn stop(&self) -> Result<Value, ToolError> {
        Err(unavailable("stop"))
    }
    fn set_mode(&self, _mode: Mode) -> Result<Value, ToolError> {
        Err(unavailable("set_mode"))
    }
    fn decide(&self, _questions: &[Value]) -> Result<Value, ToolError> {
        Err(unavailable("decide"))
    }
    fn execute_action(&self, _action: &ActionSpec, _input: &Value) -> Result<Value, ToolError> {
        Err(unavailable("execute_action"))
    }
}
