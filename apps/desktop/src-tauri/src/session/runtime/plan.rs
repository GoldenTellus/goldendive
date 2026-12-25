//! Planning and validation for the desktop task runtime.

use std::sync::Arc;

use gd_mcp::{AgentTaskRequest, ControlError};
use gd_protocol::Mode;

use crate::session::model::ConfiguredModelPlanner;
use crate::session::planner::{
    plan_instruction, unsupported_execute_op, validate_task_plan, ModelLinePlanner,
};
use crate::session::runtime::DesktopTaskRuntime;

impl DesktopTaskRuntime {
    pub(super) fn model_planner(&self) -> Option<Arc<dyn ModelLinePlanner>> {
        if let Some(planner) = &self.injected_model {
            return Some(planner.clone());
        }
        self.model_config_path.as_ref().map(|path| {
            Arc::new(ConfiguredModelPlanner::new(path.clone())) as Arc<dyn ModelLinePlanner>
        })
    }

    pub(super) fn plan_for(
        &self,
        task_id: &str,
        request: &AgentTaskRequest,
        mode: Mode,
    ) -> Result<gd_core::ActionPlan, ControlError> {
        let app = request.apps.first().map(String::as_str);
        let planner = self.model_planner();
        let plan = plan_instruction(&request.instruction, mode, app, task_id, planner.as_deref())
            .map_err(|failure| {
            if failure.code == "invalid_args" {
                ControlError::new(
                    400,
                    "invalid_args",
                    self.redactor().sanitize(&failure.message),
                )
            } else {
                ControlError::new(
                    503,
                    "planner_unavailable",
                    self.redactor().sanitize(&failure.message),
                )
            }
        })?;
        validate_task_plan(&plan).map_err(|message| {
            ControlError::new(400, "invalid_args", self.redactor().sanitize(&message))
        })?;
        if mode != Mode::DryRun {
            for step in &plan.steps {
                if let Some(reason) = unsupported_execute_op(&step.op) {
                    return Err(ControlError::new(
                        503,
                        "capability_unavailable",
                        self.redactor().sanitize(reason),
                    ));
                }
            }
        }
        Ok(plan)
    }
}
