//! `core.hand_to_user`: pause/resume for a human verification step.
use serde_json::{json, Value};

use super::args::{action_arg, check_keys, optional_bool, optional_str, require_object};
use super::{result_value, CoreToolsExecutor};
use crate::registry::ToolError;

const ACTION_ID: &str = "core.hand_to_user";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HandToUserState {
    pub paused: bool,
    pub reason: Option<String>,
    pub app: Option<String>,
}

#[derive(Debug, Default)]
pub(crate) struct HandState {
    pub paused: bool,
    pub reason: Option<String>,
    pub app: Option<String>,
}

impl HandState {
    pub(crate) fn snapshot(&self) -> HandToUserState {
        HandToUserState {
            paused: self.paused,
            reason: self.reason.clone(),
            app: self.app.clone(),
        }
    }
}

pub(crate) fn execute(exec: &CoreToolsExecutor, input: &Value) -> Result<Value, ToolError> {
    let input = require_object(input)?;
    check_keys(input, &["action", "reason", "app", "continue", "paused"])?;
    let legacy_continue = optional_bool(input, "continue")?;
    let legacy_paused = optional_bool(input, "paused")?;
    let action = match input.get("action") {
        Some(_) => action_arg(input, &["pause", "continue"], Some("pause"))?.to_string(),
        None => match (legacy_continue, legacy_paused) {
            (Some(true), _) => "continue".to_string(),
            (None, Some(false)) => "continue".to_string(),
            _ => "pause".to_string(),
        },
    };
    let reason = optional_str(input, "reason", 500)?.map(str::to_string);
    let app = optional_str(input, "app", 128)?.map(str::to_string);
    let state = {
        let mut guard = exec
            .hand
            .lock()
            .map_err(|_| ToolError::new("backend_error", "hand_to_user state lock is poisoned"))?;
        if action == "pause" {
            guard.paused = true;
            guard.reason = reason.clone();
            guard.app = app.clone();
        } else {
            guard.paused = false;
            guard.reason = None;
            guard.app = None;
        }
        guard.snapshot()
    };
    let summary = if state.paused {
        let suffix = state
            .reason
            .as_deref()
            .map(|reason| format!(": {reason}"))
            .unwrap_or_default();
        format!("paused for user{suffix}")
    } else {
        "handed back to agent (resumed)".to_string()
    };
    let mut value = result_value(
        ACTION_ID,
        "hand_to_user",
        &action,
        summary,
        json!({"paused": state.paused, "source": "internal"}),
    );
    value["paused"] = json!(state.paused);
    value["reason"] = json!(state.reason);
    value["app"] = json!(state.app);
    Ok(value)
}
