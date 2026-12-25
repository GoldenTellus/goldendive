use std::fs;

use super::state::{corrupt, holder_path, io_err, persist, read_holder, write_private};
use super::store::{PersistentQueue, QueueLease, QueueStatus};
use super::{sort_slots, validate_id, Holder, NewSlot, QueueSlot, SlotState};
use crate::executor::{CoreError, CoreResult};
use crate::lanes::lane_key;

impl PersistentQueue {
    pub fn enqueue(&self, request: NewSlot) -> CoreResult<QueueSlot> {
        let mut inner = self.lock()?;
        let now = inner.clock.now_ms();
        let expired = inner.prune_expired(now);
        if inner.slots.len() >= inner.capacity {
            if expired > 0 {
                let _ = persist(&inner);
            }
            return Err(CoreError::new(
                "queue_full",
                format!("queue capacity of {} reached", inner.capacity),
            ));
        }
        let seq = inner.next_seq;
        let id = match request.id {
            Some(id) => {
                let id = id.trim().to_string();
                validate_id(&id).map_err(|msg| CoreError::new("invalid_args", msg))?;
                if inner.slots.iter().any(|slot| slot.id == id) {
                    return Err(CoreError::new("duplicate_slot", "slot id already queued"));
                }
                id
            }
            None => {
                let mut candidate = format!("{now}-{seq}");
                let mut bump = 0i64;
                while inner.slots.iter().any(|slot| slot.id == candidate) {
                    bump += 1;
                    candidate = format!("{now}-{seq}-{bump}");
                }
                candidate
            }
        };
        inner.next_seq = seq.saturating_add(1);
        let cursor = request
            .cursor
            .map(|c| c.trim().chars().take(48).collect::<String>())
            .filter(|c| !c.is_empty());
        let slot = QueueSlot {
            id,
            label: super::sanitize_label(&request.label),
            priority: request.priority,
            seq,
            kind: inner.kind,
            app: lane_key(request.app.as_deref()),
            cursor,
            state: SlotState::Queued,
            created_at_ms: now,
        };
        inner.slots.push(slot.clone());
        persist(&inner)?;
        Ok(slot)
    }

    /// All slots in deterministic priority/FIFO order (expired waiting slots pruned).
    pub fn list(&self) -> CoreResult<Vec<QueueSlot>> {
        let mut inner = self.lock()?;
        let now = inner.clock.now_ms();
        if inner.prune_expired(now) > 0 {
            persist(&inner)?;
        }
        let mut slots = inner.slots.clone();
        sort_slots(&mut slots);
        Ok(slots)
    }

    pub fn status(&self) -> CoreResult<QueueStatus> {
        let inner = self.lock()?;
        let holder = read_holder(&inner.dir)?
            .and_then(|h| inner.slots.iter().find(|s| s.id == h.slot_id).cloned());
        let mut waiting: Vec<QueueSlot> = inner
            .slots
            .iter()
            .filter(|slot| slot.is_waiting())
            .cloned()
            .collect();
        sort_slots(&mut waiting);
        Ok(QueueStatus {
            kind: inner.kind,
            holder,
            waiting,
        })
    }

    pub fn peek_next(&self) -> CoreResult<Option<QueueSlot>> {
        let mut inner = self.lock()?;
        let now = inner.clock.now_ms();
        if inner.prune_expired(now) > 0 {
            persist(&inner)?;
        }
        Ok(inner.next_queued())
    }

    /// Acquire the single holder lock for the next slot (priority/FIFO head). Returns `None`
    pub fn acquire(&self, slot_id: &str, pid: u32) -> CoreResult<Option<QueueLease>> {
        let mut inner = self.lock()?;
        let now = inner.clock.now_ms();
        let mut dirty = inner.prune_expired(now) > 0;
        let slot_pos = inner.slots.iter().position(|s| s.id == slot_id);
        let Some(slot_pos) = slot_pos else {
            if dirty {
                persist(&inner)?;
            }
            return Ok(None);
        };
        if inner.slots[slot_pos].state == SlotState::Aborted {
            return Ok(None);
        }
        if let Some(holder) = read_holder(&inner.dir)? {
            if inner.probe.is_alive(holder.pid) {
                if holder.slot_id == slot_id && holder.pid == pid {
                    let token = inner.token(slot_id);
                    return Ok(Some(QueueLease {
                        slot_id: slot_id.to_string(),
                        pid,
                        app: inner.slots[slot_pos].app.clone(),
                        cancel: token,
                    }));
                }
                return Ok(None);
            }
            let _ = fs::remove_file(holder_path(&inner.dir));
            if let Some(pos) = inner.slots.iter().position(|s| s.id == holder.slot_id) {
                if inner.slots[pos].state == SlotState::Running {
                    inner.slots.remove(pos);
                    dirty = true;
                }
            }
            inner.tokens.remove(&holder.slot_id);
        }
        let head = inner.next_queued().map(|s| s.id);
        if head.as_deref() != Some(slot_id) {
            if dirty {
                persist(&inner)?;
            }
            return Ok(None);
        }
        let holder = Holder {
            slot_id: slot_id.to_string(),
            pid,
            since_ms: now,
        };
        let text = serde_json::to_string(&holder)
            .map_err(|err| corrupt(format!("cannot serialize holder: {err}")))?;
        match write_private(&holder_path(&inner.dir), &text) {
            Ok(()) => {}
            Err(err) if err.code == "io" && holder_path(&inner.dir).exists() => return Ok(None),
            Err(err) => return Err(err),
        }
        inner.slots[slot_pos].state = SlotState::Running;
        let token = inner.token(slot_id);
        inner.steer_notes.remove(slot_id);
        persist(&inner)?;
        Ok(Some(QueueLease {
            slot_id: slot_id.to_string(),
            pid,
            app: inner.slots[slot_pos].app.clone(),
            cancel: token,
        }))
    }

    /// Release a held slot and remove it from the queue.
    pub fn release(&self, slot_id: &str, pid: u32) -> CoreResult<bool> {
        let mut inner = self.lock()?;
        let mut released = false;
        if let Some(holder) = read_holder(&inner.dir)? {
            if holder.slot_id != slot_id || holder.pid != pid {
                return Ok(false);
            }
            fs::remove_file(holder_path(&inner.dir)).map_err(io_err)?;
            released = true;
        } else if inner
            .slots
            .iter()
            .any(|s| s.id == slot_id && s.state == SlotState::Running)
        {
            return Ok(false);
        }
        let before = inner.slots.len();
        inner.slots.retain(|slot| slot.id != slot_id);
        inner.tokens.remove(slot_id);
        inner.steer_notes.remove(slot_id);
        if inner.slots.len() != before || released {
            persist(&inner)?;
        }
        Ok(released || inner.slots.len() != before)
    }
}
