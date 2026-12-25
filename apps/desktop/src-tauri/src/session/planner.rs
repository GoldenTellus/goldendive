//! Deterministic line-DSL planner and the optional model-planner boundary.
//!
//! Prose that contains no executable line commands fails honestly with
//! `planner_unavailable` unless a configured/injected model planner is present.
//! There is no invented fallback plan and no fake model success.

use gd_core::{parsed_to_plan, ActionPlan, LineParser, ParsedLine};
use gd_protocol::Mode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannerFailure {
    pub code: &'static str,
    pub message: String,
}

impl PlannerFailure {
    fn invalid(message: impl Into<String>) -> Self {
        Self {
            code: "invalid_args",
            message: message.into(),
        }
    }

    pub fn unavailable(message: impl Into<String>) -> Self {
        Self {
            code: "planner_unavailable",
            message: message.into(),
        }
    }
}

/// Injected model-planner boundary: returns line-DSL commands for prose.
/// Real implementations use gd-agent's `ModelPlanner`; tests use a fake.
pub trait ModelLinePlanner: Send + Sync {
    fn plan_lines(&self, instruction: &str, mode: Mode) -> Result<String, String>;
}

/// Parse explicit line-DSL instructions into an ActionPlan.
pub fn plan_line_dsl(
    instruction: &str,
    mode: Mode,
    app: Option<&str>,
    plan_id: &str,
) -> Result<ActionPlan, PlannerFailure> {
    let trimmed = instruction.trim();
    if trimmed.is_empty() {
        return Err(PlannerFailure::invalid("instruction must not be empty"));
    }
    let mut parser = LineParser::new(None, None);
    let mut parsed = parser.feed(&format!("{trimmed}\n"), None);
    parsed.extend(parser.flush(None));
    if let Some(rejected) = parsed.iter().find_map(|item| match item {
        ParsedLine::Rejected(rejected) => Some(rejected),
        ParsedLine::Command(_) => None,
    }) {
        return Err(PlannerFailure::invalid(format!(
            "line {} rejected: {}",
            rejected.index, rejected.reason
        )));
    }
    if !parsed
        .iter()
        .any(|item| matches!(item, ParsedLine::Command(_)))
    {
        return Err(PlannerFailure::unavailable(
            "no executable line commands found (a model planner is not configured)",
        ));
    }
    let mut plan = parsed_to_plan(plan_id, mode, &parsed, None)
        .map_err(|error| PlannerFailure::invalid(sanitize(&error.reason)))?;
    if let Some(app) = app.filter(|app| !app.trim().is_empty()) {
        plan.app = Some(app.to_string());
    }
    Ok(plan)
}

/// Plan line-DSL first; for prose, optionally ask an injected/configured planner.
pub fn plan_instruction(
    instruction: &str,
    mode: Mode,
    app: Option<&str>,
    plan_id: &str,
    model: Option<&dyn ModelLinePlanner>,
) -> Result<ActionPlan, PlannerFailure> {
    match plan_line_dsl(instruction, mode, app, plan_id) {
        Ok(mut plan) => {
            filter_control_steps(&mut plan);
            if plan.steps.is_empty() {
                return Err(PlannerFailure::invalid(
                    "task plan has no executable steps after removing say/done/note",
                ));
            }
            Ok(plan)
        }
        Err(error) if error.code == "invalid_args" => Err(error),
        Err(no_commands) => {
            let Some(model) = model else {
                return Err(no_commands);
            };
            let lines = model
                .plan_lines(instruction, mode)
                .map_err(|message| PlannerFailure::unavailable(sanitize(&message)))?;
            let lines = lines.trim();
            if lines.is_empty() {
                return Err(PlannerFailure::unavailable(
                    "model planner returned no line commands",
                ));
            }
            let mut plan = plan_line_dsl(lines, mode, app, plan_id).map_err(|error| {
                PlannerFailure::unavailable(format!(
                    "model planner output rejected: {}",
                    sanitize(&error.message)
                ))
            })?;
            filter_control_steps(&mut plan);
            if plan.steps.is_empty() {
                return Err(PlannerFailure::unavailable(
                    "model planner returned no executable steps",
                ));
            }
            Ok(plan)
        }
    }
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

/// Drop non-executing control lines (`say`/`done`/`note`) so a model plan can
/// end with `done` without being rejected by the task tool allowlist.
pub fn filter_control_steps(plan: &mut ActionPlan) {
    plan.steps.retain(|step| {
        !matches!(
            step.op.as_str(),
            "control.say" | "control.done" | "memory.note"
        )
    });
}

/// Validate every plan step against the task tool allowlist.
pub fn validate_task_plan(plan: &ActionPlan) -> Result<Vec<&'static str>, String> {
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

/// Operations allowed by the task vocabulary but not implemented by the helper
/// transport; fail honestly before dispatch in execute modes. All current task
/// ops (including `app.open`) are mapped by `HelperExecutor`.
pub fn unsupported_execute_op(_op: &str) -> Option<&'static str> {
    None
}

/// Typed text values are treated as task-local secrets for redaction.
pub fn type_text_secrets(plan: &ActionPlan) -> Vec<String> {
    plan.steps
        .iter()
        .filter(|step| step.op == "text.type")
        .filter_map(|step| step.args.get("text").and_then(|value| value.as_str()))
        .filter(|text| !text.trim().is_empty())
        .map(str::to_string)
        .collect()
}

pub fn mode_from_str(raw: Option<&str>) -> Result<Mode, PlannerFailure> {
    match raw.map(str::trim) {
        None | Some("") | Some("dry-run") => Ok(Mode::DryRun),
        Some("background") => Ok(Mode::Background),
        Some("drive") => Ok(Mode::Drive),
        Some(other) => Err(PlannerFailure::invalid(format!(
            "mode: expected dry-run, background or drive (got '{}')",
            sanitize(other)
        ))),
    }
}

pub fn sanitize(message: &str) -> String {
    message
        .chars()
        .filter(|ch| !ch.is_control())
        .take(512)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_planner_accepts_safe_commands_and_rejects_prose() {
        let plan = plan_line_dsl("click 10 20", Mode::DryRun, Some("Safari"), "t1").unwrap();
        assert_eq!(plan.steps.len(), 1);
        assert_eq!(plan.steps[0].op, "pointer.click");
        assert_eq!(plan.app.as_deref(), Some("Safari"));
        assert_eq!(validate_task_plan(&plan).unwrap(), vec!["click"]);
        let prose = plan_line_dsl("please click the button", Mode::DryRun, None, "t").unwrap_err();
        assert_eq!(prose.code, "planner_unavailable");
        let rejected = plan_line_dsl("click 10", Mode::DryRun, None, "t").unwrap_err();
        assert_eq!(rejected.code, "invalid_args");
        let disallowed = plan_line_dsl("drag 1 2 3 4", Mode::DryRun, None, "t").unwrap();
        assert!(validate_task_plan(&disallowed).is_err());
        assert_eq!(mode_from_str(None).unwrap(), Mode::DryRun);
        assert_eq!(mode_from_str(Some("background")).unwrap(), Mode::Background);
        assert_eq!(mode_from_str(Some("drive")).unwrap(), Mode::Drive);
        assert_eq!(
            mode_from_str(Some("guide")).unwrap_err().code,
            "invalid_args"
        );
        assert_eq!(unsupported_execute_op("app.open"), None);
        let open = plan_line_dsl("open \"Safari\"", Mode::Background, None, "t").unwrap();
        assert_eq!(open.steps[0].op, "app.open");
        assert_eq!(validate_task_plan(&open).unwrap(), vec!["open_app"]);
    }
}
