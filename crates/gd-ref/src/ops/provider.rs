//! Deterministic fake provider stream diagnostics for `provider.stream`.
//!
//! Uses `gd_model::FakeProvider` (scripted deltas, optional failure) modeled after StarDive
//! `src/freefall/providers/fake.py` (default script and 7-character chunks) and OpenSkydive
//! `test/fake-brain.js`. No network, key or real provider is used.
//!
//! Accepted `args` (all optional unless noted):
//! - `deltas`: array of strings streamed as-is; takes precedence over `text`/`prompt`.
//! - `text`: string split into chunks of `chunk` characters (UTF-8 scalar values, default 7).
//! - `prompt`: string; passed to `FakeProvider::stream` (it is ignored by the fake) and,
//!   without `deltas`/`text`, selects the default scripted reply.
//! - `chunk`: positive integer chunk size for `text`/default script (default 7).
//! - `fail`: string; makes `FakeProvider::failing` emit one error event instead of deltas.
//!
//! Result shape (single JSON object; no protocol event frames are emitted):
//! `{events:[{type:"delta",text}|{type:"done"}|{type:"error",message}], text, done, error, source}`.
//! `events` is the `ProviderEvent` list in order; `text` concatenates delta text; `done` is
//! false only on an error event; `error` is the error message or null.

use gd_model::{FakeProvider, ProviderEvent};
use serde_json::{json, Value};

use crate::ops::common::err;
use crate::protocol::RefError;

pub const SOURCE: &str = "gd-model-fake-provider-diagnostic";
/// Default scripted reply (StarDive providers/fake.py `DEFAULT_SCRIPT`).
pub const DEFAULT_SCRIPT: &str = "open \"Safari\"\nwait 500\ndone \"opened Safari (scripted)\"\n";
const DEFAULT_CHUNK: usize = 7;

#[derive(Debug)]
pub struct FakeRun {
    pub events: Vec<ProviderEvent>,
    pub text: String,
    pub error: Option<String>,
}

fn event_json(event: ProviderEvent) -> Value {
    match event {
        ProviderEvent::Delta(text) => json!({"type": "delta", "text": text}),
        ProviderEvent::Done => json!({"type": "done"}),
        ProviderEvent::Error(message) => json!({"type": "error", "message": message}),
    }
}

pub fn events_json(events: &[ProviderEvent]) -> Vec<Value> {
    events.iter().cloned().map(event_json).collect()
}

fn chunk_text(text: &str, size: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    chars.chunks(size).map(|c| c.iter().collect()).collect()
}

fn chunk_size(args: &Value) -> Result<usize, RefError> {
    match args.get("chunk") {
        None | Some(Value::Null) => Ok(DEFAULT_CHUNK),
        Some(v) => v
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|n| *n > 0)
            .ok_or_else(|| err("bad_request", "chunk must be a positive integer")),
    }
}

fn string_field<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>, RefError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(err("bad_request", format!("{key} must be a string"))),
    }
}

fn scripted_deltas(args: &Value, use_default: bool) -> Result<Vec<String>, RefError> {
    let size = chunk_size(args)?;
    if let Some(v) = args.get("deltas").filter(|v| !v.is_null()) {
        let items = v
            .as_array()
            .ok_or_else(|| err("bad_request", "deltas must be an array of strings"))?;
        let mut out = Vec::with_capacity(items.len());
        for item in items {
            out.push(
                item.as_str()
                    .ok_or_else(|| err("bad_request", "deltas must contain strings"))?
                    .to_string(),
            );
        }
        return Ok(out);
    }
    if let Some(text) = string_field(args, "text")? {
        return Ok(chunk_text(text, size));
    }
    if string_field(args, "prompt")?.is_some() || use_default {
        return Ok(chunk_text(DEFAULT_SCRIPT, size));
    }
    Ok(Vec::new())
}

/// Validate provider args and run the gd-model `FakeProvider` deterministically.
pub fn run_scripted(args: &Value, use_default: bool) -> Result<FakeRun, RefError> {
    if !args.is_null() && !args.is_object() {
        return Err(err("bad_request", "provider args must be an object"));
    }
    let fail = string_field(args, "fail")?.map(str::to_owned);
    let deltas = scripted_deltas(args, use_default)?;
    let prompt = string_field(args, "prompt")?.unwrap_or("");
    let provider = match fail {
        Some(message) => FakeProvider::failing(message),
        None => FakeProvider::new(deltas),
    };
    let events = provider.stream(prompt);
    let mut text = String::new();
    let mut error = None;
    for event in &events {
        match event {
            ProviderEvent::Delta(d) => text.push_str(d),
            ProviderEvent::Error(message) => error = Some(message.clone()),
            ProviderEvent::Done => {}
        }
    }
    Ok(FakeRun {
        events,
        text,
        error,
    })
}

/// `provider.stream`: return the scripted `ProviderEvent` list as one JSON result.
pub fn stream(args: &Value) -> Result<Value, RefError> {
    let run = run_scripted(args, true)?;
    Ok(json!({
        "events": events_json(&run.events),
        "text": run.text,
        "done": run.error.is_none(),
        "error": run.error,
        "source": SOURCE
    }))
}
