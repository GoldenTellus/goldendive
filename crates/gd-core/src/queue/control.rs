use std::sync::Arc;

use super::state::persist;
use super::store::PersistentQueue;
use super::{sort_slots, AbortOutcome, Priority, QueueSlot, SlotState, SteerOutcome};
use crate::executor::CoreResult;
use crate::policy::CancelToken;

impl PersistentQueue {
    pub fn abort(&self, slot_id: &str) -> CoreResult<AbortOutcome> {
        let mut inner = self.lock()?;
        let Some(pos) = inner.slots.iter().position(|s| s.id == slot_id) else {
            return Ok(AbortOutcome::NotFound);
        };
        match inner.slots[pos].state {
            SlotState::Queued => {
                inner.slots.remove(pos);
                inner.tokens.remove(slot_id);
                persist(&inner)?;
                Ok(AbortOutcome::AbortedQueued)
            }
            SlotState::Running => {
                inner.slots[pos].state = SlotState::Aborted;
                if let Some(token) = inner.tokens.get(slot_id) {
                    token.cancel("aborted by queue");
                }
                persist(&inner)?;
                Ok(AbortOutcome::CancelledRunning)
            }
            SlotState::Aborted => Ok(AbortOutcome::CancelledRunning),
        }
    }

    /// Abort every queued slot and cancel running tokens; holders stay until released.
    pub fn abort_all(&self) -> CoreResult<usize> {
        let mut inner = self.lock()?;
        for slot in &inner.slots {
            if slot.state == SlotState::Running {
                if let Some(token) = inner.tokens.get(&slot.id) {
                    token.cancel("aborted by queue");
                }
            }
        }
        let mut count = 0usize;
        for slot in &mut inner.slots {
            match slot.state {
                SlotState::Queued => count += 1,
                SlotState::Running => {
                    slot.state = SlotState::Aborted;
                    count += 1;
                }
                SlotState::Aborted => {}
            }
        }
        inner.slots.retain(|slot| slot.state != SlotState::Queued);
        persist(&inner)?;
        Ok(count)
    }

    /// Steer a slot: waiting slots jump to the front (Critical, lowest seq); running slots accept
    /// an in-memory note (never persisted).
    pub fn steer(&self, slot_id: &str, note: Option<&str>) -> CoreResult<SteerOutcome> {
        let mut inner = self.lock()?;
        let Some(pos) = inner.slots.iter().position(|s| s.id == slot_id) else {
            return Ok(SteerOutcome::NotFound);
        };
        match inner.slots[pos].state {
            SlotState::Running => {
                if let Some(note) = note {
                    let bounded: String =
                        note.chars().filter(|c| !c.is_control()).take(200).collect();
                    inner.steer_notes.insert(slot_id.to_string(), bounded);
                }
                Ok(SteerOutcome::Running { delivered: true })
            }
            SlotState::Queued => {
                inner.slots[pos].priority = Priority::Critical;
                inner.slots[pos].seq = inner.front_seq;
                inner.front_seq = inner.front_seq.saturating_sub(1);
                persist(&inner)?;
                let position = inner
                    .next_queued()
                    .map(|s| s.id == slot_id)
                    .unwrap_or(false);
                let mut waiting: Vec<QueueSlot> = inner
                    .slots
                    .iter()
                    .filter(|s| s.is_waiting())
                    .cloned()
                    .collect();
                sort_slots(&mut waiting);
                let pos = waiting
                    .iter()
                    .position(|s| s.id == slot_id)
                    .map(|i| i + 1)
                    .unwrap_or_else(|| usize::from(position));
                Ok(SteerOutcome::Queued { position: pos })
            }
            SlotState::Aborted => Ok(SteerOutcome::NotFound),
        }
    }

    /// Update a waiting slot's priority without moving its sequence.
    pub fn set_priority(&self, slot_id: &str, priority: Priority) -> CoreResult<bool> {
        let mut inner = self.lock()?;
        let Some(slot) = inner.slots.iter_mut().find(|s| s.id == slot_id) else {
            return Ok(false);
        };
        if slot.state != SlotState::Queued {
            return Ok(false);
        }
        slot.priority = priority;
        persist(&inner)?;
        Ok(true)
    }

    /// Latest in-memory steer note for a running slot, if any.
    pub fn steer_note(&self, slot_id: &str) -> Option<String> {
        self.lock().ok()?.steer_notes.get(slot_id).cloned()
    }

    /// Cancel token for a running slot (useful to attach to `RunOptions::cancel`).
    pub fn cancel_token(&self, slot_id: &str) -> Option<Arc<CancelToken>> {
        self.lock().ok()?.tokens.get(slot_id).cloned()
    }

    pub fn is_aborted(&self, slot_id: &str) -> bool {
        match self.lock() {
            Ok(inner) => inner
                .slots
                .iter()
                .find(|s| s.id == slot_id)
                .is_some_and(|s| s.state == SlotState::Aborted),
            Err(_) => true,
        }
    }
}
