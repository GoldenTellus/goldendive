//! Read-only session queries and session-status composition.

use serde_json::Value;

use crate::session::error::SessionError;
use crate::session::service::{ServiceState, SessionService};
use crate::session::types::{
    ApprovalSummaryView, PendingApprovalView, QueueSummaryView, SessionHistoryView,
    SessionStateEvent, SessionStatusView, SessionTaskView, TaskState, DEFAULT_MODE, HISTORY_LIMIT,
    SESSION_LIMITATIONS, SESSION_MODES,
};
use crate::session::util::now_ms;

impl SessionService {
    pub fn session_status(&self) -> SessionStatusView {
        let helper = self.runtime.helper_health();
        let snapshot = self.plane_snapshot().ok();
        let current = snapshot
            .as_ref()
            .and_then(|value| self.current_task_from_snapshot(value));
        let history_count = self
            .task_history()
            .map(|view| view.entries.len())
            .unwrap_or(0);
        let persisted = self.persisted_enabled();
        let active_task_id = current
            .as_ref()
            .filter(|task| task.status == TaskState::Running)
            .map(|task| task.task_id.clone());
        let active_status = current
            .as_ref()
            .filter(|task| task.status == TaskState::Running)
            .map(|task| task.status);
        let pending = current.as_ref().and_then(|task| task.pending.clone());
        let mode = current
            .as_ref()
            .map(|task| task.mode.clone())
            .or_else(|| {
                self.lock_state().ok().and_then(|state| {
                    state
                        .order
                        .back()
                        .and_then(|id| state.tasks.get(id))
                        .map(|task| task.mode.clone())
                })
            })
            .unwrap_or_else(|| DEFAULT_MODE.to_string());
        let waiting = usize::from(pending.is_some());
        let active = usize::from(active_task_id.is_some());
        let state = if !helper.available {
            if helper.code == "unsupported" {
                "unsupported".to_string()
            } else {
                "helper_unavailable".to_string()
            }
        } else if pending.is_some() {
            "waiting_approval".to_string()
        } else if active_task_id.is_some() {
            "running".to_string()
        } else {
            "ready".to_string()
        };
        let detail = if !helper.available {
            format!(
                "Helper socket unavailable ({}): {}",
                helper.code, helper.detail
            )
        } else if pending.is_some() {
            "Helper socket available; task is suspended waiting for explicit approval.".to_string()
        } else if active_task_id.is_some() {
            "Helper socket available; one task is running.".to_string()
        } else {
            "Helper socket available; session ready (dry-run default; background explicit; drive needs consent + confirmation)."
                .to_string()
        };
        let approval = ApprovalSummaryView {
            pending: pending.is_some(),
            count: waiting,
            approval_id: pending.as_ref().map(|item| item.approval_id.clone()),
            name: pending.as_ref().map(|item| item.name.clone()),
        };
        SessionStatusView {
            state,
            simulated: false,
            live_probe: helper.live_probe,
            mode,
            default_mode: DEFAULT_MODE.to_string(),
            modes: SESSION_MODES
                .iter()
                .map(|mode| (*mode).to_string())
                .collect(),
            socket_path: helper.socket_path.clone(),
            helper_available: helper.available,
            helper,
            active_task_id,
            active_status,
            pending_approval: pending,
            queue: QueueSummaryView {
                max_concurrent: 1,
                active,
                waiting_approval: waiting,
                history_count,
                history_limit: HISTORY_LIMIT,
                persisted,
                detail: if persisted {
                    "single active /agent/task slot in gd-mcp ControlPlane; pending approvals suspend the slot; desktop task rows/history persisted in SQLite TaskStore".into()
                } else {
                    "single active /agent/task slot in gd-mcp ControlPlane; pending approvals suspend the slot; in-memory history (no TaskStore attached)".into()
                },
            },
            approval,
            history_count,
            detail,
            limitations: SESSION_LIMITATIONS
                .iter()
                .map(|item| (*item).to_string())
                .collect(),
        }
    }

    pub fn task_status(
        &self,
        task_id: Option<String>,
    ) -> Result<Option<SessionTaskView>, SessionError> {
        let state = self.lock_state()?;
        if let Some(task_id) = task_id {
            return state
                .tasks
                .get(&task_id)
                .cloned()
                .map(Some)
                .ok_or_else(|| SessionError::not_found(format!("unknown task id: {task_id}")));
        }
        Ok(state
            .order
            .back()
            .and_then(|id| state.tasks.get(id))
            .cloned())
    }

    pub fn task_history(&self) -> Result<SessionHistoryView, SessionError> {
        let entries: Vec<_> = {
            let state = self.lock_state()?;
            state
                .order
                .iter()
                .rev()
                .filter_map(|id| state.tasks.get(id))
                .map(super::convert::history_entry_from_task)
                .collect()
        };
        let entries = self.combined_history(entries)?;
        Ok(SessionHistoryView {
            count: entries.len(),
            limit: HISTORY_LIMIT,
            entries,
            simulated: false,
        })
    }

    pub fn list_pending_approval(&self) -> Result<Option<PendingApprovalView>, SessionError> {
        let snapshot = self.plane_snapshot()?;
        let Some(task_id) = snapshot.get("task_id").and_then(Value::as_str) else {
            return Ok(None);
        };
        let Some(pending) = snapshot.get("pending").filter(|value| !value.is_null()) else {
            return Ok(None);
        };
        Ok(self.pending_view(task_id, pending))
    }

    pub fn session_state(&self) -> SessionStateEvent {
        let status = self.session_status();
        let current_task = self.task_status(None).ok().flatten().or_else(|| {
            self.plane_snapshot()
                .ok()
                .and_then(|value| self.current_task_from_snapshot(&value))
        });
        let history = self
            .task_history()
            .map(|view| view.entries)
            .unwrap_or_default();
        SessionStateEvent {
            status,
            current_task,
            history,
        }
    }

    pub(super) fn current_task_from_snapshot(&self, snapshot: &Value) -> Option<SessionTaskView> {
        let task_id = snapshot.get("task_id").and_then(Value::as_str)?;
        if task_id.trim().is_empty() {
            return None;
        }
        let (started_at, mode_hint) = self
            .lock_state()
            .ok()
            .and_then(|state| {
                state
                    .tasks
                    .get(task_id)
                    .map(|task| (task.started_at_ms, task.mode.clone()))
            })
            .unwrap_or_else(|| (now_ms(), String::new()));
        let hint = if mode_hint.is_empty() {
            None
        } else {
            Some(mode_hint.as_str())
        };
        self.task_from_snapshot(snapshot, hint, started_at)
    }
}

pub(super) fn prune_tasks(state: &mut ServiceState) {
    while state.order.len() > HISTORY_LIMIT {
        let removable = state.order.iter().position(|id| {
            state
                .tasks
                .get(id)
                .is_none_or(|task| task.status != TaskState::Running)
        });
        let Some(index) = removable else {
            break;
        };
        let Some(id) = state.order.remove(index) else {
            break;
        };
        state.tasks.remove(&id);
    }
}
