//! Persistent Desk/live task queue: bounded metadata slots with priority/FIFO ordering,
//! steering, abort and crash recovery.
//!
//! Semantics follow OpenSkydive `src/live-queue.js` and `src/desk.js` (MIT, `d4d9796d`):
//! tickets order waiters, a single `holder.lock` grants the desk, dead holders are reaped, and
//! interrupted runs are dropped instead of replayed (an action may have partially landed).
//! Persistence stores metadata only (id/label/priority/sequence/app/cursor/state/timestamps);
//! plan steps, args, typed text and secrets are never written to disk.

use gd_platform::StatePaths;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

mod config;
mod control;
mod ops;
mod state;
mod store;

pub use config::{
    Clock, ConservativeProbe, DeadPidProbe, HostProbe, ManualClock, QueueConfig, SystemClock,
};
pub use store::{PersistentQueue, QueueLease, QueueStatus};

/// Desktop/live queue aliases (same bounded persistent implementation, distinct `QueueKind`).
pub type LiveQueue = PersistentQueue;
pub type DeskQueue = PersistentQueue;

pub const DEFAULT_CAPACITY: usize = 64;
pub const DEFAULT_TTL_MS: u64 = 24 * 60 * 60 * 1000;
pub const MAX_STATE_BYTES: u64 = 1024 * 1024;
pub const MAX_LABEL_CHARS: usize = 120;
pub const MAX_ID_CHARS: usize = 64;
pub const HOLDER_FILE: &str = "holder.lock";
pub const STATE_FILE: &str = "queue.json";

/// Queue flavour: host-wide live-run queue or foreground desk lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueKind {
    Live,
    Desk,
}

impl QueueKind {
    pub fn as_str(self) -> &'static str {
        match self {
            QueueKind::Live => "live",
            QueueKind::Desk => "desk",
        }
    }
    /// Default state subdirectory under a platform state dir.
    pub fn default_dir(self, paths: &StatePaths) -> PathBuf {
        paths.state_dir.join(match self {
            QueueKind::Live => "live-queue",
            QueueKind::Desk => "desk",
        })
    }
}

/// Slot priority; higher runs first, FIFO within a priority (ascending `seq`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Low,
    #[default]
    Normal,
    High,
    Critical,
}

/// Slot lifecycle. `Aborted` is terminal metadata kept only until release/recovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotState {
    Queued,
    Running,
    Aborted,
}

/// One queued or running task slot (metadata only, never plan contents).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueSlot {
    pub id: String,
    pub label: String,
    pub priority: Priority,
    /// Order key: normal enqueue increases; steer moves a slot to the front with a lower key.
    pub seq: i64,
    pub kind: QueueKind,
    pub app: Option<String>,
    pub cursor: Option<String>,
    pub state: SlotState,
    pub created_at_ms: u64,
}

impl QueueSlot {
    pub fn is_waiting(&self) -> bool {
        self.state == SlotState::Queued
    }
}

/// Request to enqueue a slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSlot {
    pub id: Option<String>,
    pub label: String,
    pub priority: Priority,
    pub app: Option<String>,
    pub cursor: Option<String>,
}

impl NewSlot {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            id: None,
            label: label.into(),
            priority: Priority::Normal,
            app: None,
            cursor: None,
        }
    }
    pub fn with_id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
    pub fn with_priority(mut self, priority: Priority) -> Self {
        self.priority = priority;
        self
    }
    pub fn with_app(mut self, app: impl Into<String>) -> Self {
        self.app = Some(app.into());
        self
    }
    pub fn with_cursor(mut self, cursor: impl Into<String>) -> Self {
        self.cursor = Some(cursor.into());
        self
    }
}

/// Persisted holder record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holder {
    pub slot_id: String,
    pub pid: u32,
    pub since_ms: u64,
}

/// What recovery did when opening a queue directory.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RecoveryReport {
    pub loaded: usize,
    pub dropped_expired: usize,
    pub dropped_interrupted: usize,
    pub dropped_terminal: usize,
    pub truncated: usize,
    pub holder_cleared: bool,
}

/// Result of steering a slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteerOutcome {
    /// Moved a waiting slot to the front; position is 1-based among waiters.
    Queued {
        position: usize,
    },
    /// Running slot: the steer note was accepted for in-memory delivery.
    Running {
        delivered: bool,
    },
    NotFound,
}

/// Result of aborting a slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbortOutcome {
    AbortedQueued,
    CancelledRunning,
    NotFound,
}

/// Process liveness probe used to reap dead holders/tickets. Default is conservative (`true`).
pub fn sanitize_label(label: &str) -> String {
    let collapsed = label
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = if collapsed.is_empty() {
        "task".to_string()
    } else {
        collapsed
    };
    trimmed.chars().take(MAX_LABEL_CHARS).collect()
}

/// Validate/normalize a slot id: non-empty, <=64 chars, `[A-Za-z0-9._-]`.
pub fn validate_id(id: &str) -> Result<(), &'static str> {
    let id = id.trim();
    if id.is_empty() {
        return Err("slot id must not be empty");
    }
    if id.chars().count() > MAX_ID_CHARS {
        return Err("slot id is too long");
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err("slot id may only contain letters, digits, '.', '_' and '-'");
    }
    Ok(())
}

/// Tie-break ordering: priority descending, then sequence ascending (FIFO; steered slots first).
pub fn slot_order_key(slot: &QueueSlot) -> (std::cmp::Reverse<Priority>, i64) {
    (std::cmp::Reverse(slot.priority), slot.seq)
}

/// Sort slots deterministically by priority then FIFO sequence.
pub fn sort_slots(slots: &mut [QueueSlot]) {
    slots.sort_by_key(slot_order_key);
}

#[cfg(test)]
mod tests;
