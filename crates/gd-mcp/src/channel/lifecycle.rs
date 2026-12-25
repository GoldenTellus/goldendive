//! Channel standby/resident lifecycle transitions.
use serde_json::json;

use crate::channel::events::emit_locked;
use crate::channel::hub::ChannelHub;
use crate::channel::resident::{parse_followup, ShiftEdit, MAX_FOLLOWUP_AMOUNT};
use crate::channel::status::{ChannelEventKind, ChannelStatus, ResidentFollowup};
use crate::channel::types::{ChannelError, ChannelState};

impl ChannelHub {
    pub fn enter_standby(
        &self,
        channel_id: &str,
        handle: &str,
    ) -> Result<ChannelStatus, ChannelError> {
        let now = self.clock.now();
        let mut reg = self.lock()?;
        self.expire_locked(&mut reg, now);
        self.verify_handle_locked(&reg, channel_id, handle)?;
        let timeout_ms = self.config.standby_timeout.as_millis() as u64;
        let entry = reg.channels.get_mut(channel_id).expect("verified above");
        entry.state = ChannelState::Standby;
        entry.standby_until = Some(now + self.config.standby_timeout);
        entry.last_activity = now;
        emit_locked(
            &mut reg,
            channel_id,
            ChannelEventKind::Standby,
            json!({"state": "entered", "timeout_ms": timeout_ms}),
        )?;
        Ok(self.status_of(reg.channels.get(channel_id).expect("exists"), now))
    }

    /// Leave standby immediately (state returns to resident if still valid).
    pub fn exit_standby(
        &self,
        channel_id: &str,
        handle: &str,
    ) -> Result<ChannelStatus, ChannelError> {
        let now = self.clock.now();
        let mut reg = self.lock()?;
        self.expire_locked(&mut reg, now);
        self.verify_handle_locked(&reg, channel_id, handle)?;
        {
            let entry = reg.channels.get_mut(channel_id).expect("verified above");
            if entry.state == ChannelState::Standby {
                entry.state = if entry.resident_until.is_some_and(|d| now < d) {
                    ChannelState::Resident
                } else {
                    ChannelState::Attached
                };
                entry.standby_until = None;
                entry.last_activity = now;
            }
        }
        emit_locked(
            &mut reg,
            channel_id,
            ChannelEventKind::Standby,
            json!({"state": "exited"}),
        )?;
        Ok(self.status_of(reg.channels.get(channel_id).expect("exists"), now))
    }

    /// Record a `{shift}` edit, opening the 15-minute resident window.
    pub fn mark_shift(
        &self,
        channel_id: &str,
        handle: &str,
        shift: ShiftEdit,
    ) -> Result<ChannelStatus, ChannelError> {
        if shift.direction == 0
            || !shift.amount.is_finite()
            || shift.amount <= 0.0
            || shift.amount > MAX_FOLLOWUP_AMOUNT
        {
            return Err(ChannelError::invalid(
                "shift requires a direction (+/-) and positive amount",
            ));
        }
        let now = self.clock.now();
        let deadline = now + self.config.resident_timeout;
        let mut normalized = ShiftEdit::new(shift.app, shift.direction, shift.amount);
        normalized.deadline = Some(deadline);
        let mut reg = self.lock()?;
        self.expire_locked(&mut reg, now);
        self.verify_handle_locked(&reg, channel_id, handle)?;
        {
            let entry = reg.channels.get_mut(channel_id).expect("verified above");
            entry.state = ChannelState::Resident;
            entry.resident_until = Some(deadline);
            entry.standby_until = None;
            entry.shift = Some(normalized);
            entry.last_activity = now;
        }
        let timeout_ms = self.config.resident_timeout.as_millis() as u64;
        emit_locked(
            &mut reg,
            channel_id,
            ChannelEventKind::Resident,
            json!({"state": "entered", "timeout_ms": timeout_ms}),
        )?;
        Ok(self.status_of(reg.channels.get(channel_id).expect("exists"), now))
    }

    /// Accept a resident follow-up only inside the window and only when the
    /// words are a direction + amount; otherwise return `None`.
    pub fn try_resident_followup(
        &self,
        channel_id: &str,
        handle: &str,
        text: &str,
    ) -> Result<Option<ResidentFollowup>, ChannelError> {
        let now = self.clock.now();
        let mut reg = self.lock()?;
        self.expire_locked(&mut reg, now);
        self.verify_handle_locked(&reg, channel_id, handle)?;
        let Some(parsed) = parse_followup(text) else {
            return Ok(None);
        };
        let eligible = reg
            .channels
            .get(channel_id)
            .is_some_and(|entry| entry.state == ChannelState::Resident);
        if !eligible {
            return Ok(None);
        }
        {
            let entry = reg.channels.get_mut(channel_id).expect("verified above");
            entry.last_activity = now;
        }
        emit_locked(
            &mut reg,
            channel_id,
            ChannelEventKind::Resident,
            json!({"state": "followup", "direction": parsed.direction, "amount": parsed.amount}),
        )?;
        Ok(Some(parsed))
    }
}
