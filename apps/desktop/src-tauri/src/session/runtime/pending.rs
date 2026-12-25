//! Pending approval construction and storage for the desktop task runtime.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use gd_mcp::{AgentTaskRequest, AgentTaskStatus, PendingApproval, TaskUpdate};
use gd_protocol::Mode;
use serde_json::json;

use crate::session::planner::task_tool_for_op;
use crate::session::runtime::state::{PendingExecution, PendingMeta};
use crate::session::runtime::update::task_tools;
use crate::session::runtime::DesktopTaskRuntime;
use crate::session::util::now_ms;

impl DesktopTaskRuntime {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pending_update(
        &self,
        task_id: &str,
        plan: gd_core::ActionPlan,
        request: AgentTaskRequest,
        mode: Mode,
        drive_consent: bool,
        confirm_reasons: Vec<String>,
        confirm_step: Option<gd_core::Step>,
    ) -> TaskUpdate {
        let used = self.next_approval.fetch_add(1, Ordering::Relaxed);
        let approval_id = format!("{task_id}-approval-{used}");
        let mut reasons = Vec::new();
        if drive_consent {
            reasons.push("drive mode requires explicit consent and confirmation".to_string());
        }
        for reason in confirm_reasons {
            if !reasons.contains(&reason) {
                reasons.push(reason);
            }
        }
        if reasons.is_empty() {
            reasons.push("confirmation required".into());
        }
        let reason = self.redactor().sanitize(&reasons.join("; "));
        let tools = task_tools(&plan);
        let name = if drive_consent {
            "drive_consent"
        } else {
            confirm_step
                .as_ref()
                .and_then(|step| task_tool_for_op(&step.op))
                .unwrap_or("confirm")
        };
        let target = if drive_consent {
            json!({"kind": "drive_consent", "mode": "drive"})
        } else {
            let step = confirm_step.as_ref();
            json!({
                "kind": "task_plan",
                "mode": mode.as_str(),
                "stepId": step.map(|step| step.step_id.clone()),
                "op": step.map(|step| step.op.clone()),
                "tools": tools,
            })
        };
        let args = json!({
            "mode": mode.as_str(),
            "reason": reason,
            "tools": tools,
            "approvalSeconds": request.approval_seconds,
        });
        let app = request.apps.first().cloned().unwrap_or_default();
        let pending = PendingApproval {
            approval_id: approval_id.clone(),
            name: name.to_string(),
            args,
            app,
            target,
            secure_field: false,
        };
        let deadline = Instant::now() + Duration::from_secs(request.approval_seconds);
        let meta = PendingMeta {
            reason: reason.clone(),
            drive_consent,
            approval_seconds: request.approval_seconds,
            expires_at_ms: now_ms().saturating_add(request.approval_seconds.saturating_mul(1000)),
            deadline,
        };
        let execution = PendingExecution {
            approval_id,
            plan,
            request,
            mode,
            drive_consent,
            deadline,
        };
        if let Ok(mut state) = self.state.lock() {
            let entry = state.touch(task_id);
            entry.pending = Some(execution);
            entry.pending_meta = Some(meta);
            state.prune();
        }
        let mut update = TaskUpdate::new(AgentTaskStatus::Running);
        update.pending = Some(pending);
        update
    }
}
