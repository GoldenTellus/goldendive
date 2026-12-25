//! Channel SSE subscriptions, replay and event publishing helpers.
use std::sync::mpsc::{self, Receiver};

use serde_json::{json, Value};

use crate::channel::events::emit_locked;
use crate::channel::hub::ChannelHub;
use crate::channel::state::{Registry, Subscriber};
use crate::channel::status::ChannelEventKind;
use crate::channel::types::ChannelError;
use crate::session_stream::StreamRecv;
use crate::sse::SseEvent;

/// One open channel SSE subscription; dropping it unregisters and detaches an
/// SSE-attached channel when its last stream closes.
impl std::fmt::Debug for ChannelSubscription {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChannelSubscription")
            .field("channel_id", &self.channel_id)
            .field("sub_id", &self.sub_id)
            .finish_non_exhaustive()
    }
}

pub struct ChannelSubscription {
    receiver: Receiver<SseEvent>,
    channel_id: String,
    sub_id: u64,
    hub: ChannelHub,
}

impl ChannelSubscription {
    pub(crate) fn new(
        receiver: Receiver<SseEvent>,
        channel_id: String,
        sub_id: u64,
        hub: ChannelHub,
    ) -> Self {
        Self {
            receiver,
            channel_id,
            sub_id,
            hub,
        }
    }

    pub fn channel_id(&self) -> &str {
        &self.channel_id
    }

    pub fn recv_timeout(&self, timeout: std::time::Duration) -> StreamRecv {
        match self.receiver.recv_timeout(timeout) {
            Ok(event) => StreamRecv::Event(event),
            Err(mpsc::RecvTimeoutError::Timeout) => StreamRecv::Timeout,
            Err(mpsc::RecvTimeoutError::Disconnected) => StreamRecv::Closed,
        }
    }

    pub(crate) fn is_alive(&self) -> bool {
        self.hub.has_channel(&self.channel_id)
    }
}

impl Drop for ChannelSubscription {
    fn drop(&mut self) {
        self.hub.unsubscribe_drop(&self.channel_id, self.sub_id);
    }
}

impl ChannelHub {
    /// Subscribe to events of an existing channel (validated by handle).
    pub fn subscribe(
        &self,
        channel_id: &str,
        handle: &str,
        last_event_id: Option<u64>,
    ) -> Result<ChannelSubscription, ChannelError> {
        let mut reg = self.lock()?;
        let now = self.clock.now();
        self.expire_locked(&mut reg, now);
        self.verify_handle_locked(&reg, channel_id, handle)?;
        self.subscribe_locked(&mut reg, channel_id, last_event_id)
    }

    pub(crate) fn subscribe_locked(
        &self,
        reg: &mut Registry,
        channel_id: &str,
        last_event_id: Option<u64>,
    ) -> Result<ChannelSubscription, ChannelError> {
        let config = &self.config;
        let capacity = config
            .max_event_log
            .max(config.max_streams_per_channel)
            .max(1);
        let (sender, receiver) = mpsc::sync_channel(capacity);
        let sub_id = reg.next_sub_id();
        let replay: Vec<SseEvent>;
        {
            let Some(entry) = reg.channels.get_mut(channel_id) else {
                return Err(ChannelError::not_found(
                    "unknown_channel",
                    "channel is not attached",
                ));
            };
            if entry.subscribers.len() >= config.max_streams_per_channel {
                return Err(ChannelError::new(
                    429,
                    "channel_stream_limit",
                    "too many event streams for this channel",
                ));
            }
            replay = match last_event_id {
                Some(last) => entry
                    .events
                    .iter()
                    .filter(|stored| stored.id > last)
                    .map(|stored| stored.event.clone())
                    .collect(),
                None => Vec::new(),
            };
            for event in replay {
                if sender.try_send(event).is_err() {
                    return Err(ChannelError::new(
                        429,
                        "channel_stream_limit",
                        "channel replay buffer is full",
                    ));
                }
            }
            entry.subscribers.push(Subscriber { id: sub_id, sender });
        }
        Ok(ChannelSubscription::new(
            receiver,
            channel_id.to_string(),
            sub_id,
            self.clone(),
        ))
    }

    pub(crate) fn unsubscribe_drop(&self, channel_id: &str, sub_id: u64) {
        let Ok(mut reg) = self.registry.lock() else {
            return;
        };
        let detach = {
            let Some(entry) = reg.channels.get_mut(channel_id) else {
                return;
            };
            entry.subscribers.retain(|sub| sub.id != sub_id);
            entry.sse_attached && entry.subscribers.is_empty()
        };
        if detach {
            let _ = emit_locked(
                &mut reg,
                channel_id,
                ChannelEventKind::Detached,
                json!({"reason": "stream_closed"}),
            );
            reg.remove(channel_id);
        }
    }

    /// Publish a versioned event to one channel's SSE listeners.
    pub fn publish_event(
        &self,
        channel_id: &str,
        kind: ChannelEventKind,
        data: Value,
    ) -> Result<u64, ChannelError> {
        let mut reg = self.lock()?;
        let now = self.clock.now();
        self.expire_locked(&mut reg, now);
        emit_locked(&mut reg, channel_id, kind, data)
    }

    /// Publish a delegated task message (no tool args/results).
    pub fn publish_task(
        &self,
        channel_id: &str,
        run_id: &str,
        thread_id: Option<&str>,
        text: &str,
    ) -> Result<u64, ChannelError> {
        let run_id = bounded_label(run_id, 128, "run_id")?;
        let thread_id = thread_id
            .map(|value| bounded_label(value, 128, "thread_id"))
            .transpose()?;
        let text: String = text.chars().filter(|c| *c != '\0').take(8192).collect();
        self.publish_event(
            channel_id,
            ChannelEventKind::Task,
            json!({"run_id": run_id, "thread_id": thread_id, "text": text}),
        )
    }

    /// Publish a steer message for an in-progress delegated run.
    pub fn publish_steer(
        &self,
        channel_id: &str,
        run_id: &str,
        text: &str,
    ) -> Result<u64, ChannelError> {
        let run_id = bounded_label(run_id, 128, "run_id")?;
        let text: String = text.chars().filter(|c| *c != '\0').take(8192).collect();
        self.publish_event(
            channel_id,
            ChannelEventKind::Steer,
            json!({"run_id": run_id, "text": text}),
        )
    }
}

fn bounded_label(value: &str, max: usize, field: &str) -> Result<String, ChannelError> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) || trimmed.chars().count() > max
    {
        return Err(ChannelError::invalid(format!("{field}: invalid value")));
    }
    Ok(trimmed.to_string())
}
