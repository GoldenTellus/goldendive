use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const TRACE_RETENTION_DAYS: u32 = 30;
pub const TRACE_MAX_BYTES: u64 = 200 * 1024 * 1024;
pub const REDACTED: &str = "[redacted]";

const SENSITIVE_KEYS: [&str; 12] = [
    "password",
    "secret",
    "token",
    "api_key",
    "apikey",
    "authorization",
    "auth",
    "cookie",
    "body",
    "text",
    "typed_line",
    "credential",
];

/// Recursively redact sensitive fields before persistence.
pub fn redact_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                if SENSITIVE_KEYS.iter().any(|s| k.eq_ignore_ascii_case(s)) {
                    out.insert(k.clone(), Value::String(REDACTED.into()));
                } else {
                    out.insert(k.clone(), redact_value(v));
                }
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(redact_value).collect()),
        other => other.clone(),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceEvent {
    pub ts: u64,
    pub run_id: String,
    pub seq: u64,
    pub kind: String,
    pub data: Value,
}

impl TraceEvent {
    pub fn new(run_id: impl Into<String>, seq: u64, kind: impl Into<String>, data: Value) -> Self {
        Self {
            ts: 0,
            run_id: run_id.into(),
            seq,
            kind: kind.into(),
            data,
        }
    }
    pub fn with_ts(mut self, ts: u64) -> Self {
        self.ts = ts;
        self
    }
    pub fn redacted(&self) -> Self {
        Self {
            data: redact_value(&self.data),
            ..self.clone()
        }
    }
}

pub trait TraceSink {
    fn write(&mut self, event: &TraceEvent) -> Result<(), String>;
}

/// Bounded in-memory trace store with total byte accounting (default 30d/200MB policy constants).
#[derive(Debug, Clone)]
pub struct TraceStore {
    max_bytes: u64,
    events: Vec<TraceEvent>,
    bytes: u64,
}

impl Default for TraceStore {
    fn default() -> Self {
        Self {
            max_bytes: TRACE_MAX_BYTES,
            events: Vec::new(),
            bytes: 0,
        }
    }
}

impl TraceStore {
    pub fn new(max_bytes: u64) -> Self {
        Self {
            max_bytes,
            events: Vec::new(),
            bytes: 0,
        }
    }
    pub fn events(&self) -> &[TraceEvent] {
        &self.events
    }
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
    pub fn write_redacted(&mut self, event: &TraceEvent) -> Result<(), String> {
        let redacted = event.redacted();
        let line = serde_json::to_string(&redacted).map_err(|e| e.to_string())?;
        let size = line.len() as u64 + 1;
        if size > self.max_bytes {
            return Err("trace event exceeds store limit".into());
        }
        self.events.push(redacted);
        self.bytes = self.bytes.saturating_add(size);
        while self.bytes > self.max_bytes && !self.events.is_empty() {
            let removed = self.events.remove(0);
            let size = serde_json::to_string(&removed)
                .map(|s| s.len() as u64 + 1)
                .unwrap_or(0);
            self.bytes = self.bytes.saturating_sub(size);
        }
        Ok(())
    }
}

impl TraceSink for TraceStore {
    fn write(&mut self, event: &TraceEvent) -> Result<(), String> {
        self.write_redacted(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn redacts_nested_sensitive_fields() {
        let v = json!({"token": "abc", "nested": {"password": "x", "ok": 1}, "list": [{"text": "hello"}]});
        let r = redact_value(&v);
        assert_eq!(r["token"], REDACTED);
        assert_eq!(r["nested"]["password"], REDACTED);
        assert_eq!(r["nested"]["ok"], 1);
        assert_eq!(r["list"][0]["text"], REDACTED);
    }

    #[test]
    fn store_redacts_and_evicts_by_size() {
        let mut store = TraceStore::new(200);
        let e = TraceEvent::new(
            "run1",
            1,
            "request",
            json!({"password": "pw", "app": "Safari"}),
        )
        .with_ts(5);
        store.write_redacted(&e).unwrap();
        assert_eq!(store.events()[0].data["password"], REDACTED);
        assert_eq!(store.events()[0].data["app"], "Safari");
        for i in 0..20 {
            store
                .write_redacted(&TraceEvent::new("run1", i, "step", json!({"n": i})))
                .unwrap();
        }
        assert!(store.bytes() <= 200);
        assert_eq!(TRACE_RETENTION_DAYS, 30);
        assert_eq!(TRACE_MAX_BYTES, 200 * 1024 * 1024);
    }
}
