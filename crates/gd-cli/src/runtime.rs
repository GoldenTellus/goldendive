//! Runtime wiring shared by `serve` and `mcp`: helper socket probing, deterministic
//! line-DSL task planning and the `/agent/task` runtime adapter.
#![forbid(unsafe_code)]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gd_core::{parsed_to_plan, ActionPlan, LineParser, ParsedLine};
use gd_mcp::{
    ActRequest, AgentTaskRequest, AgentTaskRuntime, AgentTaskStatus, ControlError, HelperCall,
    LiveRuntimeBackend, RuntimeBackend, SocketHelperCall, TaskStepRecord, TaskUpdate, ToolError,
};
use gd_platform::{HelperRequest, PlatformError};
use gd_protocol::Mode;
use serde_json::{json, Value};

pub const HELPER_PROBE_TIMEOUT: Duration = Duration::from_secs(2);
const NOTE_MAX_CHARS: usize = 200;

/// Build the real live runtime backend over the owner-only helper socket.
pub fn live_backend(socket: &Path, token: Option<String>) -> LiveRuntimeBackend {
    let call = SocketHelperCall::new(socket).with_auth_token(token);
    LiveRuntimeBackend::from_helper_call(call)
}

/// Read-only helper health probe used to decide/report runtime availability.
pub fn probe_helper(socket: &Path, token: Option<&str>) -> Result<(), String> {
    let call = SocketHelperCall::new(socket)
        .with_timeout(HELPER_PROBE_TIMEOUT)
        .with_auth_token(token.map(str::to_string));
    match call.call(HelperRequest::new(1, "health")) {
        Ok(reply) if reply.ok => Ok(()),
        Ok(reply) => {
            let code = reply.code.as_deref().unwrap_or("helper_error");
            let message = reply
                .error
                .as_deref()
                .unwrap_or("helper health check failed");
            Err(format!("{code}: {}", sanitize(message)))
        }
        Err(error) => Err(describe_platform_error(&error)),
    }
}

fn describe_platform_error(error: &PlatformError) -> String {
    match error {
        PlatformError::Io(message) => sanitize(message),
        PlatformError::Protocol(message) => sanitize(message),
        PlatformError::Auth(message) => sanitize(message),
        PlatformError::Timeout => "helper request timed out".into(),
    }
}

/// Structured planner error; `code` distinguishes bad syntax from a missing model planner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanError {
    pub code: &'static str,
    pub message: String,
}

impl PlanError {
    fn invalid(message: impl Into<String>) -> Self {
        Self {
            code: "invalid_args",
            message: message.into(),
        }
    }

    fn planner_unavailable(message: impl Into<String>) -> Self {
        Self {
            code: "planner_unavailable",
            message: message.into(),
        }
    }
}

/// Parse explicit line-DSL instructions into an ActionPlan. There is no model
/// planner in the CLI; prose-only instructions fail honestly with
/// `planner_unavailable` instead of guessing.
pub fn plan_from_instruction(
    instruction: &str,
    mode: Mode,
    app: Option<&str>,
    plan_id: &str,
) -> Result<ActionPlan, PlanError> {
    let trimmed = instruction.trim();
    if trimmed.is_empty() {
        return Err(PlanError::invalid("instruction must not be empty"));
    }
    let mut parser = LineParser::new(None, None);
    let mut parsed = parser.feed(&format!("{trimmed}\n"), None);
    parsed.extend(parser.flush(None));
    if let Some(rejected) = parsed.iter().find_map(|item| match item {
        ParsedLine::Rejected(rejected) => Some(rejected),
        ParsedLine::Command(_) => None,
    }) {
        return Err(PlanError::invalid(format!(
            "line {} rejected: {}",
            rejected.index, rejected.reason
        )));
    }
    if parsed.is_empty() {
        return Err(PlanError::planner_unavailable(
            "no executable line commands found (a model planner is not configured in the CLI)",
        ));
    }
    let mut plan = parsed_to_plan(plan_id, mode, &parsed, None)
        .map_err(|error| PlanError::invalid(sanitize(&error.reason)))?;
    if let Some(app) = app.filter(|app| !app.trim().is_empty()) {
        plan.app = Some(app.to_string());
    }
    Ok(plan)
}

/// Map an IR step op to the `/agent/task` allowed tool vocabulary (scope A-05).
pub fn task_tool_for_op(op: &str) -> Option<&'static str> {
    match op {
        "observe.region" => Some("observe"),
        "pointer.click" => Some("click"),
        "text.type" => Some("type_text"),
        "key.chord" => Some("press_key"),
        "pointer.scroll" => Some("scroll"),
        "wait.duration" | "wait.condition" => Some("wait_for"),
        "app.open" => Some("open_app"),
        _ => None,
    }
}

fn validate_task_plan(plan: &ActionPlan) -> Result<Vec<&'static str>, String> {
    if plan.steps.is_empty() {
        return Err("task plan has no steps".into());
    }
    let mut tools = Vec::with_capacity(plan.steps.len());
    for step in &plan.steps {
        let Some(tool) = task_tool_for_op(&step.op) else {
            return Err(format!(
                "step '{}' is not allowed by the /agent/task tool allowlist",
                sanitize(&step.op)
            ));
        };
        tools.push(tool);
    }
    Ok(tools)
}

/// `/agent/task` runtime backed by the real helper executor and a deterministic
/// line-DSL planner. Default mode is dry-run; background must be chosen explicitly.
pub struct CliTaskRuntime {
    backend: Arc<dyn RuntimeBackend>,
    mode: Mode,
    probe: Option<Arc<dyn Fn() -> Result<(), String> + Send + Sync>>,
}

impl CliTaskRuntime {
    pub fn new(backend: Arc<dyn RuntimeBackend>, mode: Mode) -> Self {
        Self {
            backend,
            mode,
            probe: None,
        }
    }

    pub fn with_probe(
        mut self,
        probe: impl Fn() -> Result<(), String> + Send + Sync + 'static,
    ) -> Self {
        self.probe = Some(Arc::new(probe));
        self
    }

    fn helper_error(code: &'static str, message: impl Into<String>) -> ControlError {
        ControlError::new(503, code, sanitize(&message.into()))
    }

    fn map_backend_error(error: ToolError) -> ControlError {
        match error.code {
            "capability_unavailable"
            | "helper_io"
            | "helper_timeout"
            | "helper_auth_failed"
            | "helper_protocol"
            | "helper_redial" => ControlError::new(503, error.code, sanitize(&error.message)),
            "invalid_args" => ControlError::invalid(sanitize(&error.message)),
            _ => ControlError::internal(sanitize(&error.message)),
        }
    }

    fn update_from_value(&self, plan: &ActionPlan, value: Value) -> TaskUpdate {
        let effect = value
            .get("effect")
            .and_then(Value::as_str)
            .unwrap_or("unverifiable")
            .to_string();
        let timed_out = value
            .get("timed_out")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let aborted = value
            .get("aborted")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let receipts = value
            .get("receipts")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let status = if timed_out {
            AgentTaskStatus::Timeout
        } else if aborted {
            AgentTaskStatus::Stopped
        } else if effect == "refused" {
            AgentTaskStatus::Error
        } else {
            AgentTaskStatus::Done
        };
        let mut update = TaskUpdate::new(status);
        for (index, step) in plan.steps.iter().enumerate() {
            let tool = task_tool_for_op(&step.op).unwrap_or("observe");
            let receipt = receipts
                .iter()
                .find(|receipt| {
                    receipt.get("step_id").and_then(Value::as_str) == Some(step.step_id.as_str())
                })
                .or_else(|| receipts.get(index));
            let effect = receipt
                .and_then(|receipt| receipt.get("effect"))
                .and_then(Value::as_str)
                .map(str::to_string);
            let note = receipt.and_then(|receipt| {
                receipt
                    .get("error_code")
                    .and_then(Value::as_str)
                    .or_else(|| receipt.get("hint").and_then(Value::as_str))
                    .map(|text| text.chars().take(NOTE_MAX_CHARS).collect::<String>())
            });
            update.steps.push(TaskStepRecord {
                tool: tool.to_string(),
                app: plan.app.clone(),
                effect,
                note,
            });
        }
        if status == AgentTaskStatus::Error {
            let error_code = value
                .pointer("/receipts/0/error_code")
                .and_then(Value::as_str)
                .unwrap_or("refused");
            let hint = value
                .pointer("/receipts/0/hint")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| "task plan was refused".to_string());
            update.error = Some(json!({
                "code": error_code,
                "message": sanitize(&hint),
            }));
        }
        update.result = Some(json!({
            "effect": effect,
            "mode": self.mode.as_str(),
            "steps_run": value.get("steps_run").cloned().unwrap_or(Value::Null),
            "timed_out": timed_out,
            "aborted": aborted,
            "receipts": receipts,
        }));
        update
    }
}

impl AgentTaskRuntime for CliTaskRuntime {
    fn planner_available(&self) -> bool {
        true
    }

    fn begin(&self, task_id: &str, request: &AgentTaskRequest) -> Result<TaskUpdate, ControlError> {
        if self.mode == Mode::Drive {
            return Err(ControlError::new(
                503,
                "drive_consent_required",
                "drive mode requires consent in the desktop UI",
            ));
        }
        if let Some(probe) = &self.probe {
            probe().map_err(|message| Self::helper_error("helper_unavailable", message))?;
        }
        let app = request.apps.first().map(String::as_str);
        let plan = plan_from_instruction(&request.instruction, self.mode, app, task_id).map_err(
            |error| match error.code {
                "planner_unavailable" => {
                    ControlError::new(503, "planner_unavailable", sanitize(&error.message))
                }
                _ => ControlError::invalid(sanitize(&error.message)),
            },
        )?;
        validate_task_plan(&plan).map_err(ControlError::invalid)?;
        let value = self
            .backend
            .act(ActRequest {
                app: app.unwrap_or_default().to_string(),
                plan: plan.clone(),
                raw: json!({
                    "instruction": request.instruction,
                    "apps": request.apps,
                }),
            })
            .map_err(Self::map_backend_error)?;
        Ok(self.update_from_value(&plan, value))
    }

    fn approve(
        &self,
        _task_id: &str,
        _approval_id: &str,
        _approved: bool,
    ) -> Result<TaskUpdate, ControlError> {
        Err(ControlError::conflict(
            "no_pending_approval",
            "the task is not waiting for approval",
        ))
    }

    fn stop(&self, _task_id: &str) -> Result<TaskUpdate, ControlError> {
        Ok(TaskUpdate::new(AgentTaskStatus::Stopped))
    }
}

/// Shared error sanitizer: strips control characters and bounds length.
pub fn sanitize(message: &str) -> String {
    message
        .chars()
        .filter(|c| !c.is_control())
        .take(512)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gd_core::FakeExecutor;
    use gd_mcp::LiveRuntimeBackend;

    #[test]
    fn plan_parser_only_accepts_explicit_line_commands() {
        let plan =
            plan_from_instruction("click 10 20", Mode::DryRun, Some("Safari"), "p1").unwrap();
        assert_eq!(plan.steps.len(), 1);
        assert_eq!(plan.steps[0].op, "pointer.click");
        assert_eq!(plan.app.as_deref(), Some("Safari"));
        assert_eq!(validate_task_plan(&plan).unwrap(), vec!["click"]);
        let prose =
            plan_from_instruction("please click the button", Mode::DryRun, None, "p").unwrap_err();
        assert_eq!(prose.code, "planner_unavailable");
        for empty in ["", "   "] {
            let error = plan_from_instruction(empty, Mode::DryRun, None, "p").unwrap_err();
            assert_eq!(error.code, "invalid_args", "{empty:?}");
        }
        let rejected = plan_from_instruction("click 10", Mode::DryRun, None, "p").unwrap_err();
        assert_eq!(rejected.code, "invalid_args");
        let plan =
            plan_from_instruction("drag 1 2 3 4", Mode::DryRun, Some("Safari"), "p").unwrap();
        assert!(validate_task_plan(&plan).is_err());
    }

    #[test]
    fn task_runtime_uses_plan_allowlist_and_probe() {
        let executor = Arc::new(FakeExecutor::new());
        let runtime = LiveRuntimeBackend::new(executor.clone());
        let task = CliTaskRuntime::new(Arc::new(runtime), Mode::DryRun);
        let request = AgentTaskRequest {
            instruction: "click 10 20".into(),
            apps: vec!["Safari".into()],
            max_turns: 20,
            max_seconds: 300,
            approve: gd_mcp::ApproveMode::Acts,
            approval_seconds: 300,
        };
        let update = task.begin("task-1", &request).unwrap();
        assert_eq!(update.status, AgentTaskStatus::Done);
        assert_eq!(update.steps.len(), 1);
        assert_eq!(update.steps[0].tool, "click");
        assert_eq!(update.steps[0].effect.as_deref(), Some("unverifiable"));
        assert!(executor.dispatched_ops().is_empty());

        let disallowed = AgentTaskRequest {
            instruction: "drag 1 2 3 4".into(),
            ..request.clone()
        };
        let error = task.begin("task-2", &disallowed).unwrap_err();
        assert_eq!((error.status, error.code), (400, "invalid_args"));

        let prose = AgentTaskRequest {
            instruction: "please click the button".into(),
            ..request.clone()
        };
        let error = task.begin("task-prose", &prose).unwrap_err();
        assert_eq!((error.status, error.code), (503, "planner_unavailable"));

        let probed = CliTaskRuntime::new(
            Arc::new(LiveRuntimeBackend::new(Arc::new(FakeExecutor::new()))),
            Mode::DryRun,
        )
        .with_probe(|| Err("socket missing".into()));
        let error = probed.begin("task-3", &request).unwrap_err();
        assert_eq!((error.status, error.code), (503, "helper_unavailable"));

        let stopped = task.stop("task-1").unwrap();
        assert_eq!(stopped.status, AgentTaskStatus::Stopped);
        assert!(task.approve("task-1", "a", true).is_err());
    }
}
