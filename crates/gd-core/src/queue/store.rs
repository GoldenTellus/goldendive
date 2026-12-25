use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use super::state::{
    corrupt, holder_path, io_err, persist, read_holder, read_limited, Inner, PersistedState,
    STATE_VERSION,
};
use super::{sort_slots, QueueConfig, QueueKind, QueueSlot, RecoveryReport, SlotState, STATE_FILE};
use crate::executor::{CoreError, CoreResult};
use crate::policy::CancelToken;

#[derive(Debug, Clone)]
pub struct QueueLease {
    pub slot_id: String,
    pub pid: u32,
    pub app: Option<String>,
    pub cancel: Arc<CancelToken>,
}

impl QueueLease {
    pub fn cancel_token(&self) -> &CancelToken {
        &self.cancel
    }
}

/// Current holder and waiting slots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueStatus {
    pub kind: QueueKind,
    pub holder: Option<QueueSlot>,
    pub waiting: Vec<QueueSlot>,
}

/// File-backed persistent queue with bounded metadata and atomic state updates.
pub struct PersistentQueue {
    pub(super) inner: Mutex<Inner>,
}
impl PersistentQueue {
    /// Open (or create) a queue directory with default bounds, clock and conservative probe.
    pub fn open(dir: impl Into<PathBuf>, kind: QueueKind) -> CoreResult<Self> {
        Self::open_with(dir, kind, QueueConfig::default())
    }

    pub fn open_with(
        dir: impl Into<PathBuf>,
        kind: QueueKind,
        config: QueueConfig,
    ) -> CoreResult<Self> {
        let dir = dir.into();
        fs::create_dir_all(&dir).map_err(io_err)?;
        let now = config.clock.now_ms();
        let mut report = RecoveryReport::default();
        let state_path = dir.join(STATE_FILE);
        let mut state = match read_limited(&state_path)? {
            Some(text) => {
                let doc: PersistedState = serde_json::from_str(&text)
                    .map_err(|_| corrupt("queue.json is not valid JSON"))?;
                if doc.version != STATE_VERSION || doc.kind != kind {
                    return Err(corrupt(format!(
                        "queue.json version/kind mismatch (version {}, kind {:?})",
                        doc.version, doc.kind
                    )));
                }
                report.loaded = doc.slots.len();
                doc
            }
            None => PersistedState {
                version: STATE_VERSION,
                kind,
                next_seq: 1,
                front_seq: -1,
                slots: Vec::new(),
            },
        };
        let had_state = state_path.exists();
        state.slots.retain(|slot| slot.kind == kind);
        let holder = read_holder(&dir)?;
        let holder_alive = match &holder {
            Some(h) => config.probe.is_alive(h.pid),
            None => false,
        };
        if holder.is_some() && !holder_alive {
            let _ = fs::remove_file(holder_path(&dir));
            report.holder_cleared = true;
        }
        let holder_id = holder
            .as_ref()
            .filter(|_| holder_alive)
            .map(|h| h.slot_id.clone());
        if let Some(id) = &holder_id {
            if !state
                .slots
                .iter()
                .any(|s| s.id == *id && s.state == SlotState::Running)
            {
                let _ = fs::remove_file(holder_path(&dir));
                report.holder_cleared = true;
                report.dropped_interrupted += 1;
            }
        }
        let live_holder = holder_id.filter(|_| holder_path(&dir).exists());
        let mut kept = Vec::with_capacity(state.slots.len());
        for slot in state.slots {
            if Some(&slot.id) == live_holder.as_ref() {
                kept.push(slot);
                continue;
            }
            match slot.state {
                SlotState::Running => report.dropped_interrupted += 1,
                SlotState::Aborted => report.dropped_terminal += 1,
                SlotState::Queued => {
                    if now.saturating_sub(slot.created_at_ms) > config.ttl_ms {
                        report.dropped_expired += 1;
                    } else {
                        kept.push(slot);
                    }
                }
            }
        }
        state.slots = kept;
        sort_slots(&mut state.slots);
        if state.slots.len() > config.capacity {
            let extra = state.slots.len() - config.capacity;
            let mut holder_slot = None;
            state.slots.retain(|s| {
                if Some(&s.id) == live_holder.as_ref() {
                    holder_slot = Some(s.clone());
                    false
                } else {
                    true
                }
            });
            state.slots.truncate(
                config
                    .capacity
                    .saturating_sub(usize::from(holder_slot.is_some())),
            );
            if let Some(slot) = holder_slot {
                state.slots.push(slot);
            }
            state.slots.truncate(config.capacity);
            sort_slots(&mut state.slots);
            report.truncated = extra;
        }
        let max_seq = state.slots.iter().map(|s| s.seq).max().unwrap_or(0);
        state.next_seq = state.next_seq.max(max_seq + 1).max(1);
        let min_seq = state.slots.iter().map(|s| s.seq).min().unwrap_or(0);
        if state.front_seq >= min_seq {
            state.front_seq = min_seq - 1;
        }
        report.loaded = state.slots.len();
        let inner = Inner {
            dir,
            kind,
            capacity: config.capacity,
            ttl_ms: config.ttl_ms,
            clock: config.clock,
            probe: config.probe,
            next_seq: state.next_seq,
            front_seq: state.front_seq,
            slots: state.slots,
            tokens: HashMap::new(),
            steer_notes: HashMap::new(),
            recovery: report,
        };
        let changed = had_state
            || !inner.slots.is_empty()
            || inner.recovery.holder_cleared
            || inner.recovery.dropped_expired > 0;
        if changed {
            persist(&inner)?;
        }
        Ok(Self {
            inner: Mutex::new(inner),
        })
    }

    /// Open the live-run queue under a platform state directory.
    pub fn open_live(dir: impl Into<PathBuf>) -> CoreResult<Self> {
        Self::open(dir, QueueKind::Live)
    }

    /// Open the foreground desk queue under a platform state directory.
    pub fn open_desk(dir: impl Into<PathBuf>) -> CoreResult<Self> {
        Self::open(dir, QueueKind::Desk)
    }

    pub fn dir(&self) -> PathBuf {
        self.lock().expect("queue lock").dir.clone()
    }

    pub fn kind(&self) -> QueueKind {
        self.lock().expect("queue lock").kind
    }

    pub fn recovery_report(&self) -> RecoveryReport {
        self.lock().expect("queue lock").recovery.clone()
    }

    pub(super) fn lock(&self) -> CoreResult<MutexGuard<'_, Inner>> {
        self.inner
            .lock()
            .map_err(|_| CoreError::new("queue_poisoned", "queue lock poisoned"))
    }
}
