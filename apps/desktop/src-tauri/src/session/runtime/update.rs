//! TaskUpdate construction: SafetyGate pre-check, outcome/receipt mapping and
//! deny/error updates. All strings are redacted before leaving the runtime.

use gd_core::{
    effect_name, ActionEffect, ActionPlan, ConsentHook, CoreError, PlanOutcome, Receipt,
    RunOptions, Step,
};
use gd_mcp::{AgentTaskStatus, ControlError, TaskStepRecord, TaskUpdate};
use gd_platform::PlatformKind;
use gd_protocol::Mode;
use gd_safety::{Approval, ConfirmDecision, ConfirmRequest, Platform, Verdict};
use serde_json::{json, Value};

use crate::session::planner::{sanitize, task_tool_for_op};
use crate::session::redact::Redactor;
use crate::session::types::ReceiptView;

const MAX_RECEIPTS: usize = 30;
const NOTE_MAX: usize = 200;

pub struct ApprovedApproval;

impl Approval for ApprovedApproval {
    fn confirm(&self, _request: &ConfirmRequest) -> ConfirmDecision {
        ConfirmDecision::Approved
    }
}

pub struct ApprovedConsent;

impl ConsentHook for ApprovedConsent {
    fn consent_plan(&self, _plan: &ActionPlan) -> bool {
        true
    }
    fn confirm_step(&self, _plan: &ActionPlan, _step: &Step, _reason: &str) -> ConfirmDecision {
        ConfirmDecision::Approved
    }
}

pub fn platform_from_current() -> Platform {
    match PlatformKind::current() {
        PlatformKind::Macos => Platform::Macos,
        PlatformKind::Windows => Platform::Windows,
        PlatformKind::Linux => Platform::Linux,
    }
}

/// Evaluate SafetyGate for every step; returns unique confirm reasons + first
/// step that requires confirmation. Deny verdicts flow through to Engine receipts.
pub fn safety_confirm_steps(plan: &ActionPlan) -> (Vec<String>, Option<Step>) {
    let opts = RunOptions {
        platform: platform_from_current(),
        ..RunOptions::default()
    };
    let mut reasons = Vec::new();
    let mut first_step = None;
    for step in &plan.steps {
        let decision = gd_core::validate::evaluate_safety(plan, step, &opts);
        if decision.verdict == Verdict::Confirm {
            if first_step.is_none() {
                first_step = Some(step.clone());
            }
            let reason = sanitize(&decision.reason);
            if !reasons.contains(&reason) {
                reasons.push(reason);
            }
        }
    }
    (reasons, first_step)
}

pub fn update_from_outcome(
    redactor: &Redactor,
    plan: &ActionPlan,
    mode: Mode,
    outcome: &PlanOutcome,
) -> TaskUpdate {
    let effect = effect_name(outcome.effect);
    let status = if outcome.aborted {
        AgentTaskStatus::Stopped
    } else if outcome.timed_out {
        AgentTaskStatus::Timeout
    } else if outcome.effect == ActionEffect::Refused {
        AgentTaskStatus::Error
    } else {
        AgentTaskStatus::Done
    };
    let receipt_views: Vec<ReceiptView> = outcome
        .receipts
        .iter()
        .map(|receipt| receipt_view(redactor, receipt))
        .collect();
    let mut update = TaskUpdate::new(status);
    for (index, step) in plan.steps.iter().enumerate() {
        let tool = task_tool_for_op(&step.op).unwrap_or("unknown");
        let receipt = outcome
            .receipts
            .iter()
            .find(|receipt| receipt.step_id.as_deref() == Some(step.step_id.as_str()))
            .or_else(|| outcome.receipts.get(index));
        let note = receipt.and_then(|receipt| {
            receipt
                .error_code
                .as_deref()
                .or(receipt.hint.as_deref())
                .map(|text| redactor.sanitize_bounded(text, NOTE_MAX))
        });
        update.steps.push(TaskStepRecord {
            tool: tool.to_string(),
            app: plan.app.clone(),
            effect: receipt.map(|receipt| effect_name(receipt.effect).to_string()),
            note,
        });
    }
    if status == AgentTaskStatus::Error {
        let first = outcome
            .receipts
            .iter()
            .find(|receipt| !receipt.ok || receipt.effect == ActionEffect::Refused);
        let code = first
            .and_then(|receipt| receipt.error_code.clone())
            .unwrap_or_else(|| "refused".into());
        let message = first
            .and_then(|receipt| receipt.hint.clone())
            .unwrap_or_else(|| "task plan was refused".into());
        update.error = Some(json!({
            "code": redactor.sanitize(&code),
            "message": redactor.sanitize(&message),
        }));
    } else if status == AgentTaskStatus::Timeout {
        update.error = Some(json!({
            "code": "timeout",
            "message": "task exceeded max_seconds",
        }));
    }
    let bounded: Vec<ReceiptView> = receipt_views
        .iter()
        .rev()
        .take(MAX_RECEIPTS)
        .cloned()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    update.result = Some(json!({
        "effect": effect,
        "mode": mode.as_str(),
        "stepsRun": outcome.steps_run,
        "timedOut": outcome.timed_out,
        "aborted": outcome.aborted,
        "receipts": bounded,
    }));
    update
}

fn receipt_view(redactor: &Redactor, receipt: &Receipt) -> ReceiptView {
    ReceiptView {
        step_id: receipt.step_id.clone(),
        ok: receipt.ok,
        effect: effect_name(receipt.effect).to_string(),
        route: receipt
            .route
            .as_deref()
            .map(|route| redactor.sanitize_bounded(route, 64)),
        error_code: receipt
            .error_code
            .as_deref()
            .map(|code| redactor.sanitize_bounded(code, 64)),
        hint: receipt
            .hint
            .as_deref()
            .map(|hint| redactor.sanitize_bounded(hint, NOTE_MAX)),
        evidence: receipt.evidence.as_ref().map(|value| {
            let text = match value {
                Value::String(text) => text.clone(),
                other => serde_json::to_string(other).unwrap_or_default(),
            };
            redactor.sanitize_bounded(&text, NOTE_MAX)
        }),
    }
}

pub fn denied_update(redactor: &Redactor, mode: Mode, code: &str, message: &str) -> TaskUpdate {
    let mut update = TaskUpdate::new(AgentTaskStatus::Error);
    update.error = Some(json!({
        "code": code,
        "message": redactor.sanitize(message),
    }));
    update.result = Some(json!({
        "effect": "refused",
        "mode": mode.as_str(),
        "denied": true,
        "stepsRun": 0,
        "timedOut": false,
        "aborted": false,
        "receipts": [],
    }));
    update
}

pub fn timed_out_update(redactor: &Redactor, mode: Mode) -> TaskUpdate {
    let mut update = TaskUpdate::new(AgentTaskStatus::Timeout);
    update.error = Some(json!({
        "code": "confirmation_timeout",
        "message": redactor.sanitize("approval window expired; timeout counts as deny"),
    }));
    update.result = Some(json!({
        "effect": "refused",
        "mode": mode.as_str(),
        "denied": true,
        "stepsRun": 0,
        "timedOut": true,
        "aborted": false,
        "receipts": [],
    }));
    update
}

pub fn helper_unavailable(redactor: &Redactor, message: &str) -> ControlError {
    ControlError::new(503, "helper_unavailable", redactor.sanitize(message))
}

pub fn map_core_error(redactor: &Redactor, error: CoreError) -> ControlError {
    let message = redactor.sanitize(&error.message);
    match error.code {
        "capability_unavailable" => ControlError::new(503, "helper_unavailable", message),
        "helper_io" => ControlError::new(503, "helper_io", message),
        "helper_timeout" => ControlError::new(503, "helper_timeout", message),
        "helper_auth_failed" => ControlError::new(503, "helper_auth_failed", message),
        "helper_protocol" => ControlError::new(503, "helper_protocol", message),
        "helper_denied" => ControlError::new(503, "helper_denied", message),
        "helper_busy" => ControlError::new(503, "helper_busy", message),
        "helper_stale" => ControlError::new(503, "helper_stale", message),
        "helper_failed"
        | "helper_error"
        | "helper_not_found"
        | "helper_ambiguous"
        | "helper_needs_focus"
        | "helper_permission"
        | "helper_screen_locked" => ControlError::new(503, "helper_failed", message),
        "invalid_args" => ControlError::new(400, "invalid_args", message),
        "blocked_safety" | "blocked_readonly" | "app_not_allowed" => {
            ControlError::new(409, "blocked_safety", message)
        }
        "drive_consent_required" => ControlError::new(400, "drive_consent_required", message),
        "drive_consent_denied" => ControlError::new(409, "drive_consent_denied", message),
        "confirmation_required"
        | "confirmation_denied"
        | "confirmation_timeout"
        | "confirmation_withdrawn" => ControlError::new(409, "confirmation_denied", message),
        "unsupported_op" | "unsupported" => {
            ControlError::new(503, "capability_unavailable", message)
        }
        "stale_context" | "stale_target" => ControlError::new(409, "stale_context", message),
        _ => ControlError::new(500, "runtime_error", message),
    }
}

pub fn task_tools(plan: &ActionPlan) -> Vec<&'static str> {
    plan.steps
        .iter()
        .filter_map(|step| task_tool_for_op(&step.op))
        .collect()
}
