use gd_model::{Delta, GuardEvent, StreamGuard};
use serde_json::{json, Value};

use crate::ops::common::err;
use crate::protocol::RefError;

fn guard_json(event: GuardEvent) -> Value {
    match event {
        GuardEvent::Accept(d) => json!({
            "kind": "accept",
            "text": d.text,
            "offset": d.offset,
            "attempt": d.attempt
        }),
        GuardEvent::Duplicate => json!({"kind": "duplicate"}),
        GuardEvent::Gap { expected, got } => {
            json!({"kind": "gap", "expected": expected, "got": got})
        }
        GuardEvent::Restart => json!({"kind": "restart"}),
        GuardEvent::Stale => json!({"kind": "stale"}),
        GuardEvent::Diverged { expected, got } => {
            json!({"kind": "diverged", "expected": expected, "got": got})
        }
        GuardEvent::CapReached => json!({"kind": "cap_reached"}),
    }
}

/// Feed provider stream deltas through gd-model StreamGuard (diagnostic; not upstream oracle).
pub fn feed(args: &Value) -> Result<Value, RefError> {
    let deltas = args
        .get("deltas")
        .and_then(Value::as_array)
        .ok_or_else(|| err("bad_request", "stream.feed requires args.deltas array"))?;
    let mut guard = StreamGuard::new();
    let mut events = Vec::with_capacity(deltas.len());
    for d in deltas {
        let text = d
            .get("text")
            .and_then(Value::as_str)
            .ok_or_else(|| err("bad_request", "each delta requires string text"))?;
        let offset = d
            .get("offset")
            .and_then(Value::as_u64)
            .ok_or_else(|| err("bad_request", "each delta requires integer offset"))?
            as usize;
        let attempt = d.get("attempt").and_then(Value::as_u64).unwrap_or(0);
        let attempt =
            u8::try_from(attempt).map_err(|_| err("bad_request", "delta attempt must fit u8"))?;
        events.push(guard_json(guard.feed(Delta {
            text: text.to_string(),
            offset,
            attempt,
        })));
    }
    Ok(json!({
        "events": events,
        "emitted": guard.emitted(),
        "next_offset": guard.next_offset(),
        "source": "gd-model-stream-guard-diagnostic"
    }))
}
