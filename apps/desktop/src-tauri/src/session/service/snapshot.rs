//! Snapshot storage: control-plane response -> typed view, bounded map + TaskStore.

use serde_json::Value;

use crate::session::error::SessionError;
use crate::session::service::query::prune_tasks;
use crate::session::service::SessionService;
use crate::session::types::SessionTaskView;

impl SessionService {
    pub(super) fn store_snapshot(
        &self,
        snapshot: &Value,
        mode_hint: Option<&str>,
    ) -> Result<SessionTaskView, SessionError> {
        let started_at = {
            let state = self.lock_state()?;
            snapshot
                .get("task_id")
                .and_then(Value::as_str)
                .and_then(|id| state.tasks.get(id))
                .map(|task| task.started_at_ms)
                .unwrap_or_else(crate::session::util::now_ms)
        };
        let view = self
            .task_from_snapshot(snapshot, mode_hint, started_at)
            .ok_or_else(|| SessionError::internal("control plane returned no task_id"))?;
        let (newly_inserted, previous) = {
            let mut state = self.lock_state()?;
            let task_id = view.task_id.clone();
            let newly_inserted = !state.tasks.contains_key(&task_id);
            let previous = state.tasks.get(&task_id).map(|task| task.status);
            if newly_inserted {
                state.order.push_back(task_id.clone());
            }
            state.tasks.insert(task_id, view.clone());
            prune_tasks(&mut state);
            (newly_inserted, previous)
        };
        self.persist_view(&view, newly_inserted, previous);
        Ok(view)
    }
}
