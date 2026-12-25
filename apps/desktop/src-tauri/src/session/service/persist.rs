//! SQLite TaskStore persistence for the desktop session service.
//!
//! Task rows track title/status (`active`/`done`) and terminal snapshots are
//! appended to the `history` table as redacted JSON (`kind = "session_task"`),
//! so `task_history` survives app restarts without storing raw instructions.
//! The control-plane task counter is seeded from the persisted max id so
//! `task-N` ids never repeat across restarts.

use std::collections::HashSet;
use std::sync::Arc;

use gd_agent::TaskStore;

use crate::session::error::SessionError;
use crate::session::service::SessionService;
use crate::session::types::{SessionHistoryEntry, SessionTaskView, TaskState, HISTORY_LIMIT};

pub const TASK_HISTORY_KIND: &str = "session_task";

/// Open the desktop TaskStore under the platform state directory.
pub fn open_default_task_store() -> Option<Arc<TaskStore>> {
    let paths = gd_platform::StatePaths::current()?;
    let path = paths.state_dir.join("tasks.sqlite");
    TaskStore::open_with_session(&path, "desktop")
        .ok()
        .map(Arc::new)
}

fn task_row_id(task_id: &str) -> Option<i64> {
    task_id
        .strip_prefix("task-")
        .and_then(|raw| raw.parse::<i64>().ok())
        .filter(|id| *id > 0)
}

fn history_entry_json(view: &SessionTaskView) -> Option<String> {
    let entry = super::convert::history_entry_from_task(view);
    serde_json::to_string(&entry).ok()
}

fn load_persisted_history(store: &TaskStore) -> Vec<SessionHistoryEntry> {
    store
        .history(Some(TASK_HISTORY_KIND), HISTORY_LIMIT as i64)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|record| serde_json::from_str::<SessionHistoryEntry>(&record.text).ok())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect()
}

impl SessionService {
    /// Attach a persistent SQLite TaskStore, seed task ids from existing rows
    /// and hydrate persisted history entries.
    pub fn with_task_store(mut self, store: Arc<TaskStore>) -> Self {
        let next_seq = store.max_task_id().unwrap_or(0).saturating_add(1).max(1) as u64;
        let persisted = load_persisted_history(&store);
        let seen: HashSet<String> = persisted
            .iter()
            .map(|entry| entry.task_id.clone())
            .collect();
        self.plane = self.plane.clone().with_task_seq(next_seq);
        if let Ok(mut state) = self.state.lock() {
            state.persisted = persisted;
            state.persisted_terminal = seen;
        }
        self.store = Some(store);
        self
    }

    pub(super) fn persisted_enabled(&self) -> bool {
        self.store.is_some()
    }

    pub(super) fn persist_view(
        &self,
        view: &SessionTaskView,
        newly_inserted: bool,
        previous: Option<TaskState>,
    ) {
        let Some(store) = &self.store else {
            return;
        };
        let Some(row_id) = task_row_id(&view.task_id) else {
            return;
        };
        let title: String = view.summary.chars().take(200).collect();
        let terminal = view.status.is_terminal();

        if newly_inserted {
            let activate = view.status == TaskState::Running;
            let added = store.add(&title, activate);
            if let Ok(task) = &added {
                if task.id != row_id {
                    // Keep TaskStore consistent with the control-plane id; this
                    // only occurs if the DB was modified outside the service.
                    return;
                }
                if terminal {
                    let _ = store.done(row_id);
                }
            }
        } else if previous != Some(view.status) {
            if view.status == TaskState::Running {
                let _ = store.activate(row_id, Some(&title));
            } else if terminal {
                let _ = store.done(row_id);
            }
        }

        if terminal {
            let fresh = self
                .state
                .lock()
                .map(|mut state| state.persisted_terminal.insert(view.task_id.clone()))
                .unwrap_or(false);
            if fresh {
                if let Some(json) = history_entry_json(view) {
                    let _ = store.log(TASK_HISTORY_KIND, &json, Some(row_id));
                }
            }
        }
    }

    pub(super) fn combined_history(
        &self,
        in_memory: Vec<SessionHistoryEntry>,
    ) -> Result<Vec<SessionHistoryEntry>, SessionError> {
        let state = self.lock_state()?;
        let seen: HashSet<String> = in_memory
            .iter()
            .map(|entry| entry.task_id.clone())
            .collect();
        let mut entries = in_memory;
        for entry in &state.persisted {
            if !seen.contains(&entry.task_id) {
                entries.push(entry.clone());
            }
        }
        entries.truncate(HISTORY_LIMIT);
        Ok(entries)
    }
}
