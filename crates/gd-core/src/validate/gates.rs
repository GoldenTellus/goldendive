//! SafetyGate input construction, egress/allowlist checks and receipt summaries.
use gd_safety::{FieldInfo, GateContext, Platform, SafetyGate};
use serde_json::{json, Value};

use crate::executor::{CoreError, CoreResult};
use crate::ir::{is_mutating_op, ActionPlan, Step, Target};
use crate::policy::RunOptions;
use crate::validate::secrets::{is_secret_op, is_secret_step};

pub fn safety_line(step: &Step) -> String {
    let args = &step.args;
    match step.op.as_str() {
        "text.type" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            format!("type \"{text}\"")
        }
        "key.chord" => {
            let keys = if let Some(keys) = args.get("keys").and_then(Value::as_array) {
                keys.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("+")
            } else {
                args.get("key")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            };
            format!("press {keys}")
        }
        "key.down" => format!(
            "hold {}",
            args.get("key").and_then(Value::as_str).unwrap_or("")
        ),
        "app.quit" => "quit".into(),
        op if is_secret_op(op) => "type #password".into(),
        op => op.to_string(),
    }
}

/// Build the SafetyGate context for a step.
pub fn safety_context(plan: &ActionPlan, step: &Step, platform: Platform) -> GateContext {
    let mut ctx = GateContext {
        mode: plan.mode,
        readonly: plan.readonly,
        platform,
        app: plan.app.clone(),
        ..GateContext::default()
    };
    if is_secret_step(step) {
        ctx.field = FieldInfo {
            role: "AXSecureTextField".into(),
            label: "password".into(),
            is_plain_named: false,
            is_password: true,
        };
        ctx.target_label = Some("password".into());
    }
    if let Some(option) = step.args.get("option").and_then(Value::as_str) {
        ctx.target_label = Some(option.to_string());
    }
    if let Some(label) = step
        .args
        .get("target_label")
        .or_else(|| step.args.get("label"))
        .and_then(Value::as_str)
    {
        ctx.target_label = Some(label.to_string());
    }
    if let Some(dialog) = step.args.get("dialog_text").and_then(Value::as_str) {
        ctx.dialog_text = Some(dialog.to_string());
    }
    if let Some(typed) = step.args.get("typed_line").and_then(Value::as_str) {
        ctx.typed_line = typed.to_string();
    }
    if step.op == "text.type" {
        if let Some(text) = step.args.get("text").and_then(Value::as_str) {
            ctx.typed_line = text.to_string();
            if text.chars().count() > gd_safety::TYPED_LINE_CAP {
                ctx.typed_overflow = true;
            }
        }
    }
    ctx
}

/// Evaluate SafetyGate for a step (read-only or mutating) using the configured decider.
pub fn evaluate_safety(
    plan: &ActionPlan,
    step: &Step,
    opts: &RunOptions<'_>,
) -> gd_safety::Decision {
    let ctx = safety_context(plan, step, opts.platform);
    let line = safety_line(step);
    let local = gd_safety::LocalDecider;
    let decider = opts.decider.unwrap_or(&local);
    SafetyGate::evaluate(&line, &ctx, Some(decider))
}

/// Check app allowlist and egress provider/decider hooks before dispatch.
pub fn check_egress(plan: &ActionPlan, step: &Step, opts: &RunOptions<'_>) -> CoreResult<()> {
    if let Some(allowlist) = opts.app_allowlist {
        let mut apps: Vec<&str> = Vec::new();
        if let Some(app) = plan.app.as_deref() {
            apps.push(app);
        }
        if let Some(Target::App { app }) = &step.target {
            apps.push(app);
        }
        if let Some(app) = step.args.get("app").and_then(Value::as_str) {
            apps.push(app);
        }
        for app in apps {
            if !allowlist.allows(app) {
                return Err(CoreError::new(
                    "app_not_allowed",
                    format!("app '{app}' is not in the allowlist"),
                ));
            }
        }
    }
    if let Some(hook) = opts.egress {
        if let Some(provider) = step.args.get("provider").and_then(Value::as_str) {
            hook.policy
                .authorize_provider(provider, hook.caller)
                .map_err(|deny| CoreError::new(deny.code, deny.reason))?;
        }
        if let Some(decider) = step.args.get("decider").and_then(Value::as_str) {
            hook.policy
                .authorize_decider(decider, hook.caller)
                .map_err(|deny| CoreError::new(deny.code, deny.reason))?;
        }
    }
    Ok(())
}

/// Whether a step is mutating at the IR level (readonly ops skip safety confirmation).
pub fn mutating(step: &Step) -> bool {
    is_mutating_op(&step.op)
}

/// Build a canonical OpenSkydive-like step summary for receipts (no args/text).
pub fn step_summary(step: &Step) -> Value {
    json!({"op": step.op, "step_id": step.step_id})
}
