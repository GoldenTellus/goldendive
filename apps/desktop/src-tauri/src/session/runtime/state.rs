//! Runtime entry/cancellation state for the desktop task runtime.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Instant;

use gd_mcp::AgentTaskRequest;
use gd_protocol::Mode;

use crate::session::runtime::DesktopTaskRuntime;

pub const ENTRY_LIMIT: usize = 64;

#[derive(Debug, Clone)]
pub struct PendingMeta {
    pub reason: String,
    pub drive_consent: bool,
    pub approval_seconds: u64,
    pub expires_at_ms: u64,
    pub deadline: Instant,
}

impl PendingMeta {
    pub fn remaining_ms(&self) -> u64 {
        self.deadline
            .saturating_duration_since(Instant::now())
            .as_millis()
            .min(u128::from(u64::MAX)) as u64
    }

    pub fn expired(&self) -> bool {
        Instant::now() >= self.deadline
    }
}

pub(super) struct PendingExecution {
    pub(super) approval_id: String,
    pub(super) plan: gd_core::ActionPlan,
    pub(super) request: AgentTaskRequest,
    pub(super) mode: Mode,
    pub(super) drive_consent: bool,
    pub(super) deadline: Instant,
}

#[derive(Default)]
pub(super) struct RuntimeEntry {
    pub(super) pending: Option<PendingExecution>,
    pub(super) cancel: Option<Arc<gd_core::CancelToken>>,
    pub(super) pending_meta: Option<PendingMeta>,
}

#[derive(Default)]
pub(super) struct RuntimeState {
    pub(super) entries: HashMap<String, RuntimeEntry>,
    pub(super) order: VecDeque<String>,
}

impl RuntimeState {
    pub(super) fn touch(&mut self, task_id: &str) -> &mut RuntimeEntry {
        if !self.entries.contains_key(task_id) {
            self.entries
                .insert(task_id.to_string(), RuntimeEntry::default());
            self.order.push_back(task_id.to_string());
        }
        self.entries.entry(task_id.to_string()).or_default()
    }

    pub(super) fn prune(&mut self) {
        while self.order.len() > ENTRY_LIMIT {
            let Some(oldest) = self.order.front().cloned() else {
                break;
            };
            let idle = self
                .entries
                .get(&oldest)
                .is_some_and(|entry| entry.pending.is_none() && entry.cancel.is_none());
            if idle {
                self.order.pop_front();
                self.entries.remove(&oldest);
            } else {
                break;
            }
        }
    }
}

pub(super) struct PendingSubmission {
    pub(super) mode: Mode,
    pub(super) drive_consent: bool,
}

impl DesktopTaskRuntime {
    pub fn pending_meta(&self, task_id: &str) -> Option<PendingMeta> {
        self.state.lock().ok().and_then(|state| {
            state
                .entries
                .get(task_id)
                .and_then(|entry| entry.pending_meta.clone())
        })
    }

    pub fn set_submission(&self, mode: Mode, drive_consent: bool) {
        if let Ok(mut slot) = self.submission.lock() {
            *slot = Some(PendingSubmission {
                mode,
                drive_consent,
            });
        }
    }

    pub fn clear_submission(&self) {
        if let Ok(mut slot) = self.submission.lock() {
            *slot = None;
        }
    }

    pub(super) fn take_submission(&self) -> PendingSubmission {
        self.submission
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
            .unwrap_or(PendingSubmission {
                mode: Mode::DryRun,
                drive_consent: false,
            })
    }

    /// Cooperatively stop a pending approval or running plan.
    pub fn request_cancel(&self, requested: Option<&str>) -> bool {
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        let mut hit = false;
        if let Some(task_id) = requested {
            if let Some(entry) = state.entries.get_mut(task_id) {
                if entry.pending.take().is_some() {
                    hit = true;
                }
                entry.pending_meta = None;
                if let Some(token) = entry.cancel.take() {
                    token.cancel("stopped");
                    hit = true;
                }
            }
        } else {
            for entry in state.entries.values_mut() {
                if entry.pending.take().is_some() {
                    hit = true;
                }
                entry.pending_meta = None;
                if let Some(token) = entry.cancel.take() {
                    token.cancel("stopped");
                    hit = true;
                }
            }
        }
        hit
    }

    pub(super) fn register_cancel(&self, task_id: &str, token: Arc<gd_core::CancelToken>) {
        if let Ok(mut state) = self.state.lock() {
            state.touch(task_id).cancel = Some(token);
            state.prune();
        }
    }

    pub(super) fn clear_cancel(&self, task_id: &str) {
        if let Ok(mut state) = self.state.lock() {
            if let Some(entry) = state.entries.get_mut(task_id) {
                entry.cancel = None;
                entry.pending_meta = None;
            }
            state.prune();
        }
    }
}
