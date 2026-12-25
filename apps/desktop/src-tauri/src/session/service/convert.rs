//! Control-plane snapshot → typed session view conversion (redacted, bounded).

use serde_json::Value;

use crate::session::service::SessionService;
use crate::session::types::{
    PendingApprovalView, ReceiptView, SessionHistoryEntry, SessionTaskView, TaskErrorView,
    TaskState, TaskStepView, DEFAULT_MODE,
};
use crate::session::util::now_ms;

impl SessionService {
    pub(super) fn task_from_snapshot(
        &self,
        snapshot: &Value,
        mode_hint: Option<&str>,
        started_at_ms: u64,
    ) -> Option<SessionTaskView> {
        let task_id = snapshot
            .get("task_id")
            .and_then(Value::as_str)
            .filter(|id| !id.trim().is_empty())?
            .to_string();
        let status = TaskState::parse(
            snapshot
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("idle"),
        );
        let mode = mode_hint
            .or_else(|| snapshot.pointer("/result/mode").and_then(Value::as_str))
            .unwrap_or(DEFAULT_MODE)
            .to_string();
        let apps: Vec<String> = snapshot
            .get("apps")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|app| self.redactor().sanitize_bounded(app, 128))
                    .collect()
            })
            .unwrap_or_default();
        let steps: Vec<TaskStepView> = snapshot
            .get("steps")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| self.parse_step(item))
                    .collect()
            })
            .unwrap_or_default();
        let steps_total = snapshot
            .get("steps_total")
            .and_then(Value::as_u64)
            .unwrap_or(steps.len() as u64);
        let receipts = self.parse_receipts(snapshot);
        let pending = snapshot
            .get("pending")
            .filter(|value| !value.is_null())
            .and_then(|value| self.pending_view(&task_id, value));
        let error = snapshot
            .get("error")
            .filter(|value| !value.is_null())
            .and_then(|value| {
                let code = value.get("code").and_then(Value::as_str)?;
                let message = value.get("message").and_then(Value::as_str).unwrap_or("");
                Some(TaskErrorView {
                    code: self.redactor().sanitize_bounded(code, 64),
                    message: self.redactor().sanitize(message),
                })
            });
        let summary = task_summary(&mode, &steps, steps_total, pending.as_ref());
        Some(SessionTaskView {
            task_id,
            status,
            mode,
            apps,
            max_turns: snapshot
                .get("max_turns")
                .and_then(Value::as_u64)
                .unwrap_or(20),
            max_seconds: snapshot
                .get("max_seconds")
                .and_then(Value::as_u64)
                .unwrap_or(300),
            approve: snapshot
                .get("approve")
                .and_then(Value::as_str)
                .unwrap_or("acts")
                .to_string(),
            approval_seconds: snapshot
                .get("approval_seconds")
                .and_then(Value::as_u64)
                .unwrap_or(300),
            steps,
            steps_total,
            receipts,
            pending,
            result: snapshot.get("result").cloned(),
            error,
            summary,
            started_at_ms,
            updated_at_ms: now_ms(),
            simulated: false,
        })
    }

    fn parse_step(&self, item: &Value) -> Option<TaskStepView> {
        Some(TaskStepView {
            step: item.get("step").and_then(Value::as_u64).unwrap_or(0),
            tool: self
                .redactor()
                .sanitize_bounded(item.get("tool").and_then(Value::as_str)?, 64),
            app: item
                .get("app")
                .and_then(Value::as_str)
                .map(|app| self.redactor().sanitize_bounded(app, 128)),
            effect: item
                .get("effect")
                .and_then(Value::as_str)
                .map(|effect| self.redactor().sanitize_bounded(effect, 64)),
            note: item
                .get("note")
                .and_then(Value::as_str)
                .map(|note| self.redactor().sanitize_bounded(note, 200)),
        })
    }

    fn parse_receipts(&self, snapshot: &Value) -> Vec<ReceiptView> {
        let Some(items) = snapshot
            .pointer("/result/receipts")
            .and_then(Value::as_array)
        else {
            return Vec::new();
        };
        items
            .iter()
            .filter_map(|item| serde_json::from_value::<ReceiptView>(item.clone()).ok())
            .map(|receipt| ReceiptView {
                step_id: receipt.step_id,
                ok: receipt.ok,
                effect: self.redactor().sanitize_bounded(&receipt.effect, 64),
                route: receipt
                    .route
                    .map(|route| self.redactor().sanitize_bounded(&route, 64)),
                error_code: receipt
                    .error_code
                    .map(|code| self.redactor().sanitize_bounded(&code, 64)),
                hint: receipt
                    .hint
                    .map(|hint| self.redactor().sanitize_bounded(&hint, 200)),
                evidence: receipt
                    .evidence
                    .map(|evidence| self.redactor().sanitize_bounded(&evidence, 200)),
            })
            .collect()
    }

    pub(super) fn pending_view(&self, task_id: &str, value: &Value) -> Option<PendingApprovalView> {
        let approval_id = value
            .get("approval_id")
            .and_then(Value::as_str)?
            .to_string();
        let args = value.get("args").cloned().unwrap_or(Value::Null);
        let meta = self.runtime.pending_meta(task_id);
        let approval_seconds = meta
            .as_ref()
            .map(|meta| meta.approval_seconds)
            .unwrap_or_else(|| {
                args.get("approvalSeconds")
                    .and_then(Value::as_u64)
                    .unwrap_or(300)
            });
        let reason = meta
            .as_ref()
            .map(|meta| meta.reason.clone())
            .unwrap_or_else(|| {
                args.get("reason")
                    .and_then(Value::as_str)
                    .unwrap_or("confirmation required")
                    .to_string()
            });
        let drive_consent = meta
            .as_ref()
            .map(|meta| meta.drive_consent)
            .unwrap_or_else(|| args.get("mode").and_then(Value::as_str) == Some("drive"));
        let (expires_at_ms, remaining_ms, expired) = match &meta {
            Some(meta) => (meta.expires_at_ms, meta.remaining_ms(), meta.expired()),
            None => (
                now_ms().saturating_add(approval_seconds.saturating_mul(1000)),
                approval_seconds.saturating_mul(1000),
                false,
            ),
        };
        Some(PendingApprovalView {
            approval_id,
            name: self.redactor().sanitize_bounded(
                value
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("confirm"),
                64,
            ),
            args,
            app: self
                .redactor()
                .sanitize_bounded(value.get("app").and_then(Value::as_str).unwrap_or(""), 128),
            target: value.get("target").cloned().unwrap_or(Value::Null),
            secure_field: value
                .get("secure_field")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            reason: self.redactor().sanitize(&reason),
            drive_consent,
            approval_seconds,
            expires_at_ms,
            remaining_ms,
            expired,
        })
    }
}

pub(super) fn task_summary(
    mode: &str,
    steps: &[TaskStepView],
    steps_total: u64,
    pending: Option<&PendingApprovalView>,
) -> String {
    if let Some(pending) = pending {
        return format!("{mode} · awaiting approval ({})", pending.name);
    }
    let mut tools: Vec<&str> = Vec::new();
    for step in steps {
        if !tools.contains(&step.tool.as_str()) {
            tools.push(step.tool.as_str());
        }
    }
    if tools.is_empty() {
        format!("{mode} · no executable steps")
    } else {
        format!("{mode} · {steps_total} step(s): {}", tools.join(", "))
    }
}

pub(super) fn history_entry_from_task(task: &SessionTaskView) -> SessionHistoryEntry {
    SessionHistoryEntry {
        task_id: task.task_id.clone(),
        status: task.status,
        mode: task.mode.clone(),
        apps: task.apps.clone(),
        summary: task.summary.clone(),
        step_count: task.steps.len(),
        steps_total: task.steps_total,
        effect: task
            .result
            .as_ref()
            .and_then(|result| result.get("effect"))
            .and_then(Value::as_str)
            .map(str::to_string),
        error_code: task.error.as_ref().map(|error| error.code.clone()),
        error_message: task.error.as_ref().map(|error| error.message.clone()),
        started_at_ms: task.started_at_ms,
        updated_at_ms: task.updated_at_ms,
        simulated: false,
    }
}
