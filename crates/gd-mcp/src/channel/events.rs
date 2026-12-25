//! Channel event envelope, fan-out and bounded per-channel replay log.
use serde_json::{json, Value};

use crate::channel::state::{Registry, StoredEvent};
use crate::channel::status::{ChannelEventKind, ChannelStatus};
use crate::channel::types::{ChannelError, CHANNEL_PROTOCOL};
use crate::sse::SseEvent;

fn envelope(channel_id: &str, kind: ChannelEventKind, seq: u64, data: Value) -> Value {
    json!({
        "protocol": CHANNEL_PROTOCOL,
        "event": kind.as_str(),
        "channel_id": channel_id,
        "seq": seq,
        "data": data,
    })
}

fn sse_event(seq: u64, kind: ChannelEventKind, envelope: Value) -> SseEvent {
    SseEvent {
        id: Some(seq.to_string()),
        event: kind.as_str().to_string(),
        data: envelope.to_string(),
        retry: None,
    }
}

/// Append one event to the bounded log and fan it out to bounded listeners.
pub(crate) fn emit_locked(
    reg: &mut Registry,
    channel_id: &str,
    kind: ChannelEventKind,
    data: Value,
) -> Result<u64, ChannelError> {
    let Some(entry) = reg.channels.get_mut(channel_id) else {
        return Err(ChannelError::not_found(
            "unknown_channel",
            "channel is not attached",
        ));
    };
    let seq = entry.next_seq;
    entry.next_seq = entry.next_seq.saturating_add(1);
    let event = sse_event(seq, kind, envelope(channel_id, kind, seq, data));
    entry.events.push_back(StoredEvent {
        id: seq,
        event: event.clone(),
    });
    while entry.events.len() > entry.max_event_log {
        entry.events.pop_front();
    }
    for sub in &entry.subscribers {
        let _ = sub.sender.try_send(event.clone());
    }
    Ok(seq)
}

/// Emit the initial `attached` event; the handle is sent only on the live
/// stream (the replay log keeps the sanitized status without the handle).
pub(crate) fn emit_attached_locked(
    reg: &mut Registry,
    channel_id: &str,
    handle: &str,
    status: &ChannelStatus,
) -> Result<u64, ChannelError> {
    let Some(entry) = reg.channels.get_mut(channel_id) else {
        return Err(ChannelError::not_found(
            "unknown_channel",
            "channel is not attached",
        ));
    };
    let seq = entry.next_seq;
    entry.next_seq = entry.next_seq.saturating_add(1);
    let kind = ChannelEventKind::Attached;
    let stored = sse_event(
        seq,
        kind,
        envelope(channel_id, kind, seq, json!({"channel": status.to_json()})),
    );
    let live = sse_event(
        seq,
        kind,
        envelope(
            channel_id,
            kind,
            seq,
            json!({"channel": status.to_json(), "handle": handle}),
        ),
    );
    entry.events.push_back(StoredEvent {
        id: seq,
        event: stored,
    });
    while entry.events.len() > entry.max_event_log {
        entry.events.pop_front();
    }
    for sub in &entry.subscribers {
        let _ = sub.sender.try_send(live.clone());
    }
    Ok(seq)
}
