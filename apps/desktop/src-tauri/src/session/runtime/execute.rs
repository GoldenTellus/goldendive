//! Engine execution for the desktop task runtime.

use std::sync::Arc;

use gd_mcp::{AgentTaskRequest, ControlError, TaskUpdate};
use gd_protocol::Mode;

use crate::session::planner::type_text_secrets;
use crate::session::runtime::update::{
    helper_unavailable, map_core_error, platform_from_current, update_from_outcome,
    ApprovedApproval, ApprovedConsent,
};
use crate::session::runtime::DesktopTaskRuntime;
use crate::session::stream::TaskEventSink;
use crate::session::util::block_on;

impl DesktopTaskRuntime {
    pub(super) fn execute_plan(
        &self,
        task_id: &str,
        plan: &gd_core::ActionPlan,
        mode: Mode,
        request: &AgentTaskRequest,
        allow_approval: bool,
        drive_consent: bool,
    ) -> Result<TaskUpdate, ControlError> {
        let Some(backend) = self.active_backend() else {
            return Err(helper_unavailable(
                &self.redactor(),
                "helper transport is unavailable",
            ));
        };
        let executor = backend.executor();
        let cancel = Arc::new(gd_core::CancelToken::new());
        self.register_cancel(task_id, cancel.clone());
        let redactor = self.redactor().with_secrets(type_text_secrets(plan));
        let approval: Box<dyn gd_safety::Approval> = if allow_approval {
            Box::new(ApprovedApproval)
        } else {
            Box::new(gd_safety::DenyAllApproval)
        };
        let consent = drive_consent.then_some(ApprovedConsent);
        let event_sink = self
            .event_sink()
            .map(|sink| TaskEventSink::new(task_id, sink));
        let opts = gd_core::RunOptions {
            events: event_sink
                .as_ref()
                .map(|sink| sink as &dyn gd_core::EventSink),
            platform: platform_from_current(),
            cancel: Some(cancel.as_ref()),
            approval: Some(approval.as_ref()),
            drive_consent: consent
                .as_ref()
                .map(|consent| consent as &dyn gd_core::ConsentHook),
            max_duration_ms: Some(request.max_seconds.saturating_mul(1000)),
            reset_on_finish: true,
            ..Default::default()
        };
        let result = block_on(gd_core::Engine::run_with(plan, executor.as_ref(), &opts));
        self.clear_cancel(task_id);
        match result {
            Ok(outcome) => Ok(update_from_outcome(&redactor, plan, mode, &outcome)),
            Err(error) => Err(map_core_error(&redactor, error)),
        }
    }
}
