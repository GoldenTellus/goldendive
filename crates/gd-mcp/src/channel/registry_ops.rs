//! Channel registry operations: status, detach, handle validation and expiry.
use std::time::Instant;

use serde_json::{json, Value};

use crate::channel::events::emit_locked;
use crate::channel::hub::ChannelHub;
use crate::channel::protocol::CallRequest;
use crate::channel::state::{secure_eq, ChannelEntry, Registry};
use crate::channel::status::{ChannelEventKind, ChannelStatus};
use crate::channel::types::{ChannelError, ChannelState, ChannelType};

impl ChannelHub {
    pub fn status(&self, channel_id: &str) -> Result<ChannelStatus, ChannelError> {
        let now = self.clock.now();
        let mut reg = self.lock()?;
        self.expire_locked(&mut reg, now);
        let entry = reg
            .channels
            .get(channel_id)
            .ok_or_else(|| ChannelError::not_found("unknown_channel", "channel is not attached"))?;
        Ok(self.status_of(entry, now))
    }

    /// Public status for all attached channels (newest last).
    pub fn statuses(&self) -> Vec<ChannelStatus> {
        let now = self.clock.now();
        let Ok(mut reg) = self.lock() else {
            return Vec::new();
        };
        self.expire_locked(&mut reg, now);
        let ids = reg.order.clone();
        ids.iter()
            .filter_map(|id| reg.channels.get(id).map(|e| self.status_of(e, now)))
            .collect()
    }

    /// Detach a channel explicitly (validated by handle).
    pub fn detach(&self, channel_id: &str, handle: &str) -> Result<(), ChannelError> {
        let now = self.clock.now();
        let mut reg = self.lock()?;
        self.expire_locked(&mut reg, now);
        self.verify_handle_locked(&reg, channel_id, handle)?;
        let _ = emit_locked(
            &mut reg,
            channel_id,
            ChannelEventKind::Detached,
            json!({"reason": "client_detach"}),
        );
        reg.remove(channel_id);
        Ok(())
    }

    /// Run expiry/cleanup now; returns channel ids detached by idle timeout.
    pub fn expire(&self) -> Vec<String> {
        let now = self.clock.now();
        let Ok(mut reg) = self.lock() else {
            return Vec::new();
        };
        self.expire_locked(&mut reg, now)
    }

    pub fn has_channel(&self, channel_id: &str) -> bool {
        self.registry
            .lock()
            .map(|reg| reg.channels.contains_key(channel_id))
            .unwrap_or(false)
    }

    pub fn channel_type(&self, channel_id: &str) -> Result<ChannelType, ChannelError> {
        let now = self.clock.now();
        let mut reg = self.lock()?;
        self.expire_locked(&mut reg, now);
        reg.channels
            .get(channel_id)
            .map(|entry| entry.channel_type)
            .ok_or_else(|| ChannelError::not_found("unknown_channel", "channel is not attached"))
    }

    /// Newest attached channel of a built-in type (used by DelegateDecider).
    pub fn newest_channel_of_type(&self, channel_type: ChannelType) -> Option<String> {
        let now = self.clock.now();
        let Ok(mut reg) = self.lock() else {
            return None;
        };
        self.expire_locked(&mut reg, now);
        reg.newest(Some(channel_type)).map(|entry| entry.id.clone())
    }

    pub(crate) fn verify_handle_locked(
        &self,
        reg: &Registry,
        channel_id: &str,
        handle: &str,
    ) -> Result<(), ChannelError> {
        let entry = reg
            .channels
            .get(channel_id)
            .ok_or_else(|| ChannelError::not_found("unknown_channel", "channel is not attached"))?;
        if secure_eq(&entry.handle, handle) {
            Ok(())
        } else {
            Err(ChannelError::forbidden(
                "invalid_channel_handle",
                "channel handle does not match",
            ))
        }
    }

    pub(crate) fn resolve_call_target_locked(
        &self,
        reg: &Registry,
        request: &CallRequest,
    ) -> Result<String, ChannelError> {
        match (&request.channel_id, &request.handle) {
            (Some(channel_id), Some(handle)) => {
                self.verify_handle_locked(reg, channel_id, handle)?;
                Ok(channel_id.clone())
            }
            _ => reg
                .newest(None)
                .map(|entry| entry.id.clone())
                .ok_or_else(|| {
                    ChannelError::unavailable("channel_unavailable", "no channel is attached")
                }),
        }
    }

    pub(crate) fn status_of(&self, entry: &ChannelEntry, now: Instant) -> ChannelStatus {
        let elapsed = now.saturating_duration_since(entry.attached_at);
        let idle_elapsed = now.saturating_duration_since(entry.last_activity);
        ChannelStatus {
            channel_id: entry.id.clone(),
            channel_type: entry.channel_type,
            client: entry.client.clone(),
            bridge_id: entry.bridge_id.clone(),
            model: entry.model.clone(),
            state: entry.state,
            attached_ms: elapsed.as_millis().min(u128::from(u64::MAX)) as u64,
            idle_remaining_ms: self
                .config
                .idle_timeout
                .saturating_sub(idle_elapsed)
                .as_millis()
                .min(u128::from(u64::MAX)) as u64,
            standby_remaining_ms: if entry.state == ChannelState::Standby {
                remaining_ms(entry.standby_until, now)
            } else {
                None
            },
            resident_remaining_ms: if entry.state == ChannelState::Resident {
                remaining_ms(entry.resident_until, now)
            } else {
                None
            },
            pending_calls: entry.pending.len(),
            subscribers: entry.subscribers.len(),
        }
    }

    /// Apply standby/resident expiry and idle-timeout detach to the registry.
    pub(crate) fn expire_locked(&self, reg: &mut Registry, now: Instant) -> Vec<String> {
        let idle_timeout = self.config.idle_timeout;
        let mut emissions: Vec<(String, ChannelEventKind, Value)> = Vec::new();
        let mut remove_ids: Vec<String> = Vec::new();
        for id in reg.order.clone() {
            let Some(entry) = reg.channels.get_mut(&id) else {
                continue;
            };
            if entry.state == ChannelState::Standby
                && entry.standby_until.is_some_and(|deadline| now >= deadline)
            {
                entry.state = if entry.resident_until.is_some_and(|deadline| now < deadline) {
                    ChannelState::Resident
                } else {
                    ChannelState::Attached
                };
                entry.standby_until = None;
                entry.last_activity = now;
                emissions.push((
                    id.clone(),
                    ChannelEventKind::Standby,
                    json!({"state": "expired"}),
                ));
            }
            if entry.state == ChannelState::Resident
                && entry.resident_until.is_some_and(|deadline| now >= deadline)
            {
                entry.state = ChannelState::Attached;
                entry.resident_until = None;
                entry.shift = None;
                entry.last_activity = now;
                emissions.push((
                    id.clone(),
                    ChannelEventKind::Resident,
                    json!({"state": "expired"}),
                ));
            }
            if entry.state == ChannelState::Attached
                && now.saturating_duration_since(entry.last_activity) >= idle_timeout
            {
                remove_ids.push(id.clone());
                emissions.push((
                    id.clone(),
                    ChannelEventKind::Detached,
                    json!({"reason": "idle_timeout"}),
                ));
            }
        }
        for (id, kind, data) in emissions {
            let _ = emit_locked(reg, &id, kind, data);
        }
        for id in &remove_ids {
            reg.remove(id);
        }
        remove_ids
    }
}

fn remaining_ms(deadline: Option<Instant>, now: Instant) -> Option<u64> {
    deadline
        .and_then(|value| value.checked_duration_since(now))
        .map(|duration| duration.as_millis().min(u128::from(u64::MAX)) as u64)
}
