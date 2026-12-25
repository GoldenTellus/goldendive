//! Internal channel registry: attached channels, listeners, events and queued calls.
use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::SyncSender;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::channel::resident::ShiftEdit;
use crate::channel::types::{ChannelState, ChannelType};
use crate::clock::generate_session_id;
use crate::sse::SseEvent;

pub(crate) struct Subscriber {
    pub id: u64,
    pub sender: SyncSender<SseEvent>,
}

pub(crate) struct StoredEvent {
    pub id: u64,
    pub event: SseEvent,
}

/// A tool call waiting for a delegate worker (no backend wired). Debug redacts
/// arguments so accidental logging cannot leak payloads.
#[derive(Clone, PartialEq)]
pub struct PendingCall {
    pub call_id: String,
    pub channel_id: String,
    pub name: String,
    pub arguments: Value,
    pub timeout: Duration,
    pub run_id: Option<String>,
    pub enqueued_at: Instant,
}

impl std::fmt::Debug for PendingCall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingCall")
            .field("call_id", &self.call_id)
            .field("channel_id", &self.channel_id)
            .field("name", &self.name)
            .field("arguments", &"[redacted]")
            .field("timeout", &self.timeout)
            .field("run_id", &self.run_id)
            .finish_non_exhaustive()
    }
}

pub(crate) struct ChannelEntry {
    pub id: String,
    pub handle: String,
    pub channel_type: ChannelType,
    pub client: String,
    pub bridge_id: String,
    pub model: Option<String>,
    pub state: ChannelState,
    pub sse_attached: bool,
    pub attached_at: Instant,
    pub last_activity: Instant,
    pub standby_until: Option<Instant>,
    pub resident_until: Option<Instant>,
    pub shift: Option<ShiftEdit>,
    pub subscribers: Vec<Subscriber>,
    pub events: VecDeque<StoredEvent>,
    pub max_event_log: usize,
    pub next_seq: u64,
    pub pending: VecDeque<PendingCall>,
}

pub(crate) struct ChannelIdentity {
    pub id: String,
    pub handle: String,
    pub channel_type: ChannelType,
    pub client: String,
    pub bridge_id: String,
    pub model: Option<String>,
}

impl ChannelEntry {
    pub fn new(
        identity: ChannelIdentity,
        now: Instant,
        sse_attached: bool,
        max_event_log: usize,
    ) -> Self {
        Self {
            id: identity.id,
            handle: identity.handle,
            channel_type: identity.channel_type,
            client: identity.client,
            bridge_id: identity.bridge_id,
            model: identity.model,
            state: ChannelState::Attached,
            sse_attached,
            attached_at: now,
            last_activity: now,
            standby_until: None,
            resident_until: None,
            shift: None,
            subscribers: Vec::new(),
            events: VecDeque::new(),
            max_event_log: max_event_log.max(1),
            next_seq: 1,
            pending: VecDeque::new(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Registry {
    pub channels: HashMap<String, ChannelEntry>,
    pub order: Vec<String>,
    pub next_channel: u64,
    pub next_call: u64,
    pub next_sub: u64,
}

impl Registry {
    pub fn next_channel_id(&mut self) -> String {
        self.next_channel = self.next_channel.saturating_add(1);
        format!("ch-{}", self.next_channel)
    }

    pub fn next_call_id(&mut self) -> String {
        self.next_call = self.next_call.saturating_add(1);
        format!("call-{}", self.next_call)
    }

    pub fn next_sub_id(&mut self) -> u64 {
        self.next_sub = self.next_sub.saturating_add(1);
        self.next_sub
    }

    pub fn insert(&mut self, entry: ChannelEntry) {
        let id = entry.id.clone();
        self.order.push(id.clone());
        self.channels.insert(id, entry);
    }

    pub fn remove(&mut self, channel_id: &str) -> Option<ChannelEntry> {
        self.order.retain(|id| id != channel_id);
        self.channels.remove(channel_id)
    }

    /// Newest attached channel, optionally filtered by type.
    pub fn newest(&self, filter: Option<ChannelType>) -> Option<&ChannelEntry> {
        self.order.iter().rev().find_map(|id| {
            let entry = self.channels.get(id)?;
            if filter.is_none_or(|ty| entry.channel_type == ty) {
                Some(entry)
            } else {
                None
            }
        })
    }

    pub fn generate_handle() -> String {
        format!("chh_{}", generate_session_id())
    }
}

/// Constant-time comparison for channel handles.
pub(crate) fn secure_eq(left: &str, right: &str) -> bool {
    let a = left.as_bytes();
    let b = right.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}
