//! JSON WebSocket event codecs for Qwen Direct, OpenAI Realtime and Seed Realtime styles.
//!
//! Encoding/decoding is pure and synchronous, so protocol behavior can be tested
//! without a socket. Audio payloads are base64-encoded PCM16 (no external base64
//! crate is used). Decoders accept GA/beta aliases for OpenAI/Qwen event names and
//! the Seed-style `audio.input.*` / `transcript.*` / `tool.call*` dialect.
//!
//! Known limits (documented for BYOK follow-up): protocol version/field names are
//! normalized styles rather than vendor-specific binary framing; unsupported event
//! types are ignored while malformed JSON/fields return [`ProtocolError`].

use std::collections::{HashMap, HashSet};
use std::fmt;

use serde_json::{json, Map, Value};

use crate::realtime::event::{
    InterruptReason, RealtimeClientEvent, RealtimeEvent, RealtimeProvider, RealtimeSessionConfig,
    TurnDetection,
};

/// Maximum decoded provider audio delta size before rejecting the frame.
pub const DEFAULT_MAX_AUDIO_CHUNK_BYTES: usize = 4 * 1024 * 1024;

/// Protocol codec errors (malformed frames, invalid fields, oversized audio).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    InvalidJson(String),
    MissingField(&'static str),
    InvalidField { field: &'static str, reason: String },
    InvalidAudio(String),
    AudioTooLarge { bytes: usize, max: usize },
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidJson(message) => write!(f, "invalid JSON: {message}"),
            Self::MissingField(field) => write!(f, "missing field: {field}"),
            Self::InvalidField { field, reason } => write!(f, "invalid field {field}: {reason}"),
            Self::InvalidAudio(message) => write!(f, "invalid audio payload: {message}"),
            Self::AudioTooLarge { bytes, max } => {
                write!(f, "audio payload too large: {bytes} bytes (max {max})")
            }
        }
    }
}

impl std::error::Error for ProtocolError {}

const B64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Encode bytes as standard base64 with padding.
pub fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(B64_ALPHABET[(b0 >> 2) as usize] as char);
        out.push(B64_ALPHABET[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_ALPHABET[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_ALPHABET[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Decode standard base64 into a bounded output buffer.
pub fn base64_decode(input: &str, max_bytes: usize) -> Result<Vec<u8>, ProtocolError> {
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    let mut padding = 0u8;
    for byte in input.bytes() {
        if byte == b'=' {
            padding = padding.saturating_add(1);
            if padding > 2 {
                return Err(ProtocolError::InvalidAudio(
                    "too much base64 padding".into(),
                ));
            }
            continue;
        }
        if padding > 0 {
            return Err(ProtocolError::InvalidAudio(
                "base64 data after padding".into(),
            ));
        }
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => {
                return Err(ProtocolError::InvalidAudio(format!(
                    "invalid base64 byte {byte:#x}"
                )))
            }
        };
        acc = (acc << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            if out.len() >= max_bytes {
                return Err(ProtocolError::AudioTooLarge {
                    bytes: out.len().saturating_add(1),
                    max: max_bytes,
                });
            }
            out.push(((acc >> bits) & 0xff) as u8);
        }
    }
    if bits >= 6 {
        return Err(ProtocolError::InvalidAudio(
            "invalid base64 padding tail".into(),
        ));
    }
    Ok(out)
}

/// Construct a codec for a provider dialect.
pub fn codec_for(provider: RealtimeProvider) -> ProviderCodec {
    ProviderCodec::new(provider)
}

/// Streaming codec for one provider dialect. Must be `reset` between connections.
pub trait RealtimeCodec: Send {
    fn provider(&self) -> RealtimeProvider;
    /// Encode one client event into one or more JSON frames.
    fn encode(&mut self, event: &RealtimeClientEvent) -> Result<Vec<Value>, ProtocolError>;
    /// Decode one server JSON text frame into normalized events (unknown types are ignored).
    fn decode(&mut self, frame: &str) -> Result<Vec<RealtimeEvent>, ProtocolError>;
    /// Clear per-connection partial/function-call state (used on reconnect).
    fn reset(&mut self);
}

fn str_field<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn id_field(value: &Value, key: &str) -> Option<String> {
    match value.get(key) {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

fn item_key(value: &Value, prefix: &str) -> String {
    id_field(value, "item_id")
        .or_else(|| id_field(value, "response_id"))
        .unwrap_or_else(|| format!("{prefix}-default"))
}

fn push_partial(map: &mut HashMap<String, String>, key: String, value: &Value) -> String {
    if let Some(text) = str_field(value, "text") {
        map.insert(key, text.to_string());
        return text.to_string();
    }
    let delta = str_field(value, "delta").unwrap_or("");
    let entry = map.entry(key).or_default();
    entry.push_str(delta);
    entry.clone()
}

fn take_final(map: &mut HashMap<String, String>, key: &str, value: &Value) -> String {
    if let Some(text) = str_field(value, "transcript").or_else(|| str_field(value, "text")) {
        map.remove(key);
        return text.to_string();
    }
    map.remove(key).unwrap_or_default()
}

fn turn_detection_json(turn_detection: &Option<TurnDetection>) -> Value {
    match turn_detection {
        Some(TurnDetection::ServerVad {
            threshold,
            prefix_padding_ms,
            silence_duration_ms,
        }) => json!({
            "type": "server_vad",
            "threshold": threshold,
            "prefix_padding_ms": prefix_padding_ms,
            "silence_duration_ms": silence_duration_ms,
        }),
        Some(TurnDetection::Disabled) | None => Value::Null,
    }
}

fn session_json(cfg: &RealtimeSessionConfig, provider: RealtimeProvider) -> Value {
    let mut session = Map::new();
    session.insert("model".into(), json!(cfg.model));
    session.insert("input_audio_format".into(), json!(cfg.input_audio_format));
    session.insert("output_audio_format".into(), json!(cfg.output_audio_format));
    if let Some(voice) = &cfg.voice {
        session.insert("voice".into(), json!(voice));
    }
    if let Some(instructions) = &cfg.instructions {
        session.insert("instructions".into(), json!(instructions));
    }
    session.insert(
        "turn_detection".into(),
        turn_detection_json(&cfg.turn_detection),
    );
    if !cfg.tools.is_empty() {
        let tools: Vec<Value> = cfg
            .tools
            .iter()
            .map(|tool| {
                let mut obj = Map::new();
                obj.insert("type".into(), json!("function"));
                obj.insert("name".into(), json!(tool.name));
                if let Some(description) = &tool.description {
                    obj.insert("description".into(), json!(description));
                }
                obj.insert("parameters".into(), tool.parameters.clone());
                Value::Object(obj)
            })
            .collect();
        session.insert("tools".into(), Value::Array(tools));
    }
    if let Some(model) = &cfg.transcription_model {
        session.insert("input_audio_transcription".into(), json!({"model": model}));
    }
    match provider {
        RealtimeProvider::QwenDirect => {
            session.insert("modalities".into(), json!(["text", "audio"]));
        }
        RealtimeProvider::SeedRealtime => {
            session.insert("modalities".into(), json!(["audio", "text"]));
        }
        RealtimeProvider::OpenAiRealtime => {}
    }
    Value::Object(session)
}

fn parse_interrupt_reason(value: &Value) -> InterruptReason {
    match str_field(value, "reason")
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "muted" | "mute" | "mic_off" => InterruptReason::Muted,
        "barge_in" | "barge-in" | "speech" => InterruptReason::BargeIn,
        "cancelled" | "canceled" | "cancel" => InterruptReason::Cancelled,
        "player_stopped" | "playback_stopped" => InterruptReason::PlayerStopped,
        _ => InterruptReason::Server,
    }
}

fn extract_error(value: &Value) -> RealtimeEvent {
    let source = value
        .get("error")
        .or_else(|| value.pointer("/response/status_details/error"))
        .or_else(|| value.pointer("/response/error"))
        .unwrap_or(value);
    if let Some(text) = source.as_str() {
        return RealtimeEvent::Error {
            code: None,
            message: text.to_string(),
        };
    }
    let code = id_field(source, "code").or_else(|| id_field(source, "type"));
    let message = str_field(source, "message")
        .or_else(|| str_field(source, "code"))
        .unwrap_or("provider error")
        .to_string();
    RealtimeEvent::Error { code, message }
}

fn stringify_arguments(value: &Value) -> String {
    match value.get("arguments") {
        Some(Value::String(s)) => s.clone(),
        Some(other) if !other.is_null() => other.to_string(),
        _ => str_field(value, "arguments_delta")
            .or_else(|| str_field(value, "delta"))
            .unwrap_or("")
            .to_string(),
    }
}

struct PendingCall {
    name: Option<String>,
    arguments: String,
}

/// Stateful codec implementation for all supported provider dialects.
pub struct ProviderCodec {
    provider: RealtimeProvider,
    max_audio_chunk_bytes: usize,
    user_partials: HashMap<String, String>,
    assistant_partials: HashMap<String, String>,
    pending_calls: HashMap<String, PendingCall>,
    emitted_calls: HashSet<String>,
    last_call_id: Option<String>,
}

impl ProviderCodec {
    pub fn new(provider: RealtimeProvider) -> Self {
        Self {
            provider,
            max_audio_chunk_bytes: DEFAULT_MAX_AUDIO_CHUNK_BYTES,
            user_partials: HashMap::new(),
            assistant_partials: HashMap::new(),
            pending_calls: HashMap::new(),
            emitted_calls: HashSet::new(),
            last_call_id: None,
        }
    }

    pub fn with_max_audio_chunk_bytes(mut self, max_bytes: usize) -> Self {
        self.max_audio_chunk_bytes = max_bytes;
        self
    }

    pub fn max_audio_chunk_bytes(&self) -> usize {
        self.max_audio_chunk_bytes
    }

    fn session_type(&self) -> &'static str {
        match self.provider {
            RealtimeProvider::SeedRealtime => "session.config",
            _ => "session.update",
        }
    }

    fn append_type(&self) -> &'static str {
        match self.provider {
            RealtimeProvider::SeedRealtime => "audio.input.append",
            _ => "input_audio_buffer.append",
        }
    }

    fn commit_type(&self) -> &'static str {
        match self.provider {
            RealtimeProvider::SeedRealtime => "audio.input.commit",
            _ => "input_audio_buffer.commit",
        }
    }

    fn truncate_type(&self) -> &'static str {
        match self.provider {
            RealtimeProvider::SeedRealtime => "audio.output.truncate",
            _ => "conversation.item.truncate",
        }
    }

    fn decode_partial(&mut self, value: &Value, out: &mut Vec<RealtimeEvent>) {
        let role = str_field(value, "role").unwrap_or("user");
        let key = item_key(value, role);
        if role.eq_ignore_ascii_case("assistant") {
            let text = push_partial(&mut self.assistant_partials, key, value);
            out.push(RealtimeEvent::AssistantTranscript {
                text,
                is_final: false,
            });
        } else {
            let text = push_partial(&mut self.user_partials, key, value);
            out.push(RealtimeEvent::UserTranscript {
                text,
                is_final: false,
            });
        }
    }

    fn decode_final(&mut self, value: &Value, out: &mut Vec<RealtimeEvent>) {
        let role = str_field(value, "role").unwrap_or("user");
        let key = item_key(value, role);
        if role.eq_ignore_ascii_case("assistant") {
            let text = take_final(&mut self.assistant_partials, &key, value);
            out.push(RealtimeEvent::AssistantTranscript {
                text,
                is_final: true,
            });
        } else {
            let text = take_final(&mut self.user_partials, &key, value);
            out.push(RealtimeEvent::UserTranscript {
                text,
                is_final: true,
            });
        }
    }

    fn register_call(&mut self, value: &Value, call_id: &str, name: Option<String>) {
        let arguments = stringify_arguments(value);
        let entry = self
            .pending_calls
            .entry(call_id.to_string())
            .or_insert(PendingCall {
                name: None,
                arguments: String::new(),
            });
        if name.is_some() {
            entry.name = name;
        }
        if !arguments.is_empty() {
            entry.arguments.push_str(&arguments);
        }
        self.last_call_id = Some(call_id.to_string());
    }

    fn finalize_call(
        &mut self,
        call_id: String,
        name: Option<String>,
        arguments: Option<String>,
        out: &mut Vec<RealtimeEvent>,
    ) -> Result<(), ProtocolError> {
        if call_id.is_empty() {
            return Err(ProtocolError::MissingField("call_id"));
        }
        let pending = self.pending_calls.remove(&call_id);
        let pending_name = pending.as_ref().and_then(|p| p.name.clone());
        let pending_args = pending.map(|p| p.arguments).unwrap_or_default();
        let final_name = name
            .or(pending_name)
            .ok_or(ProtocolError::MissingField("name"))?;
        let final_args = match arguments {
            Some(args) if !args.is_empty() => args,
            _ => pending_args,
        };
        if self.emitted_calls.insert(call_id.clone()) {
            out.push(RealtimeEvent::ToolCall {
                call_id,
                name: final_name,
                arguments: final_args,
            });
        }
        Ok(())
    }

    fn decode_tool_events(
        &mut self,
        typ: &str,
        value: &Value,
        out: &mut Vec<RealtimeEvent>,
    ) -> Result<bool, ProtocolError> {
        match typ {
            "response.output_item.added" => {
                let item = value.get("item").unwrap_or(value);
                if str_field(item, "type") != Some("function_call") {
                    return Ok(true);
                }
                let call_id = id_field(item, "call_id")
                    .or_else(|| id_field(item, "id"))
                    .ok_or(ProtocolError::MissingField("call_id"))?;
                let name = str_field(item, "name").map(str::to_string);
                let args = str_field(item, "arguments").unwrap_or("").to_string();
                self.register_call(item, &call_id, name.clone());
                // `register_call` appended full args; only emit the delta once.
                out.push(RealtimeEvent::ToolCallDelta {
                    call_id,
                    name,
                    arguments_delta: args,
                });
            }
            "response.function_call_arguments.delta" => {
                let call_id = id_field(value, "call_id")
                    .or_else(|| self.last_call_id.clone())
                    .ok_or(ProtocolError::MissingField("call_id"))?;
                let delta = str_field(value, "delta").unwrap_or("").to_string();
                let name = self
                    .pending_calls
                    .get(&call_id)
                    .and_then(|p| p.name.clone());
                let entry = self
                    .pending_calls
                    .entry(call_id.clone())
                    .or_insert(PendingCall {
                        name: name.clone(),
                        arguments: String::new(),
                    });
                entry.arguments.push_str(&delta);
                self.last_call_id = Some(call_id.clone());
                out.push(RealtimeEvent::ToolCallDelta {
                    call_id,
                    name,
                    arguments_delta: delta,
                });
            }
            "response.function_call_arguments.done" => {
                let call_id = id_field(value, "call_id")
                    .or_else(|| self.last_call_id.clone())
                    .ok_or(ProtocolError::MissingField("call_id"))?;
                let name = str_field(value, "name").map(str::to_string);
                let args = str_field(value, "arguments").map(str::to_string);
                self.finalize_call(call_id, name, args, out)?;
            }
            "response.output_item.done" => {
                let item = value.get("item").unwrap_or(value);
                if str_field(item, "type") != Some("function_call") {
                    return Ok(true);
                }
                let call_id = id_field(item, "call_id")
                    .or_else(|| id_field(item, "id"))
                    .ok_or(ProtocolError::MissingField("call_id"))?;
                let name = str_field(item, "name").map(str::to_string);
                let args = str_field(item, "arguments").map(str::to_string);
                self.finalize_call(call_id, name, args, out)?;
            }
            "tool.call.delta" => {
                let call_id = id_field(value, "call_id")
                    .or_else(|| self.last_call_id.clone())
                    .ok_or(ProtocolError::MissingField("call_id"))?;
                let name = str_field(value, "name").map(str::to_string);
                let delta = str_field(value, "arguments_delta")
                    .or_else(|| str_field(value, "delta"))
                    .unwrap_or("")
                    .to_string();
                let entry = self
                    .pending_calls
                    .entry(call_id.clone())
                    .or_insert(PendingCall {
                        name: name.clone(),
                        arguments: String::new(),
                    });
                if name.is_some() {
                    entry.name = name.clone();
                }
                entry.arguments.push_str(&delta);
                self.last_call_id = Some(call_id.clone());
                out.push(RealtimeEvent::ToolCallDelta {
                    call_id,
                    name,
                    arguments_delta: delta,
                });
            }
            "tool.call" => {
                let call_id = id_field(value, "call_id")
                    .or_else(|| id_field(value, "id"))
                    .ok_or(ProtocolError::MissingField("call_id"))?;
                let name = str_field(value, "name").map(str::to_string);
                let args = stringify_arguments(value);
                let args = if args.is_empty() { None } else { Some(args) };
                self.finalize_call(call_id, name, args, out)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn decode_value(
        &mut self,
        value: &Value,
        out: &mut Vec<RealtimeEvent>,
    ) -> Result<(), ProtocolError> {
        let typ = value
            .get("type")
            .and_then(Value::as_str)
            .ok_or(ProtocolError::MissingField("type"))?;
        match typ {
            "session.created" | "session.config.ack" => {
                let session = value.get("session").unwrap_or(value);
                out.push(RealtimeEvent::SessionCreated {
                    session_id: id_field(session, "id"),
                    model: str_field(session, "model").map(str::to_string),
                });
            }
            "session.updated" => {
                let session = value.get("session").unwrap_or(value);
                out.push(RealtimeEvent::SessionUpdated {
                    model: str_field(session, "model").map(str::to_string),
                });
            }
            "input_audio_buffer.speech_started"
            | "audio.input.speech_started"
            | "vad.speech_started" => out.push(RealtimeEvent::SpeechStarted),
            "input_audio_buffer.speech_stopped"
            | "audio.input.speech_stopped"
            | "vad.speech_stopped" => out.push(RealtimeEvent::SpeechStopped),
            "conversation.item.input_audio_transcription.delta"
            | "input_audio_transcription.delta" => {
                let key = item_key(value, "user");
                let delta = str_field(value, "delta")
                    .or_else(|| str_field(value, "text"))
                    .unwrap_or("");
                let entry = self.user_partials.entry(key).or_default();
                entry.push_str(delta);
                out.push(RealtimeEvent::UserTranscript {
                    text: entry.clone(),
                    is_final: false,
                });
            }
            "conversation.item.input_audio_transcription.completed"
            | "input_audio_transcription.completed" => {
                let key = item_key(value, "user");
                let text = take_final(&mut self.user_partials, &key, value);
                out.push(RealtimeEvent::UserTranscript {
                    text,
                    is_final: true,
                });
            }
            "conversation.item.input_audio_transcription.failed" => {
                out.push(extract_error(value));
            }
            "response.audio_transcript.delta"
            | "response.output_audio_transcript.delta"
            | "assistant_transcript.delta" => {
                let key = item_key(value, "assistant");
                let delta = str_field(value, "delta")
                    .or_else(|| str_field(value, "text"))
                    .unwrap_or("");
                let entry = self.assistant_partials.entry(key).or_default();
                entry.push_str(delta);
                out.push(RealtimeEvent::AssistantTranscript {
                    text: entry.clone(),
                    is_final: false,
                });
            }
            "response.audio_transcript.done"
            | "response.output_audio_transcript.done"
            | "assistant_transcript.done" => {
                let key = item_key(value, "assistant");
                let text = take_final(&mut self.assistant_partials, &key, value);
                out.push(RealtimeEvent::AssistantTranscript {
                    text,
                    is_final: true,
                });
            }
            "response.audio.delta" | "response.output_audio.delta" | "audio.output.delta" => {
                let encoded = str_field(value, "delta")
                    .or_else(|| str_field(value, "audio"))
                    .ok_or(ProtocolError::MissingField("delta"))?;
                let bytes = base64_decode(encoded, self.max_audio_chunk_bytes)?;
                out.push(RealtimeEvent::AudioDelta {
                    bytes,
                    response_id: id_field(value, "response_id"),
                    item_id: id_field(value, "item_id"),
                });
            }
            "response.audio.done" | "response.output_audio.done" | "audio.output.done" => {
                out.push(RealtimeEvent::AudioDone {
                    response_id: id_field(value, "response_id"),
                    item_id: id_field(value, "item_id"),
                });
            }
            "response.created" => {
                let response_id = value
                    .get("response")
                    .and_then(|r| id_field(r, "id"))
                    .or_else(|| id_field(value, "response_id"));
                out.push(RealtimeEvent::ResponseStarted { response_id });
            }
            "response.done" | "response.cancelled" | "response.canceled" => {
                let response = value.get("response");
                let response_id = response
                    .and_then(|r| id_field(r, "id"))
                    .or_else(|| id_field(value, "response_id"));
                let status = response
                    .and_then(|r| str_field(r, "status"))
                    .or_else(|| str_field(value, "status"))
                    .map(str::to_string)
                    .or_else(|| {
                        (typ != "response.done").then(|| {
                            if typ == "response.cancelled" {
                                "cancelled".to_string()
                            } else {
                                "canceled".to_string()
                            }
                        })
                    });
                out.push(RealtimeEvent::ResponseDone {
                    response_id,
                    status,
                });
            }
            "conversation.item.truncated" | "interrupt" | "response.interrupted" => {
                out.push(RealtimeEvent::Interrupted {
                    reason: parse_interrupt_reason(value),
                });
            }
            "transcript.partial" | "transcript.delta" => self.decode_partial(value, out),
            "transcript.final" | "transcript.done" => self.decode_final(value, out),
            "error" | "response.failed" => out.push(extract_error(value)),
            "response.output_item.added"
            | "response.output_item.done"
            | "response.function_call_arguments.delta"
            | "response.function_call_arguments.done"
            | "tool.call.delta"
            | "tool.call" => {
                self.decode_tool_events(typ, value, out)?;
            }
            _ => {}
        }
        Ok(())
    }
}

impl RealtimeCodec for ProviderCodec {
    fn provider(&self) -> RealtimeProvider {
        self.provider
    }

    fn encode(&mut self, event: &RealtimeClientEvent) -> Result<Vec<Value>, ProtocolError> {
        match event {
            RealtimeClientEvent::SessionUpdate { session } => {
                session
                    .validate()
                    .map_err(|e| ProtocolError::InvalidField {
                        field: "session",
                        reason: e.to_string(),
                    })?;
                Ok(vec![json!({
                    "type": self.session_type(),
                    "session": session_json(session, self.provider),
                })])
            }
            RealtimeClientEvent::AudioAppend { pcm } => {
                if pcm.is_empty() {
                    return Err(ProtocolError::InvalidAudio(
                        "audio append must not be empty".into(),
                    ));
                }
                if pcm.len() % 2 != 0 {
                    return Err(ProtocolError::InvalidAudio(
                        "pcm16 audio must have an even byte length".into(),
                    ));
                }
                Ok(vec![json!({
                    "type": self.append_type(),
                    "audio": base64_encode(pcm),
                })])
            }
            RealtimeClientEvent::AudioCommit => Ok(vec![json!({"type": self.commit_type()})]),
            RealtimeClientEvent::ResponseCreate => Ok(vec![json!({"type": "response.create"})]),
            RealtimeClientEvent::ResponseCancel => Ok(vec![json!({"type": "response.cancel"})]),
            RealtimeClientEvent::ItemTruncate {
                item_id,
                content_index,
                audio_end_ms,
            } => {
                if item_id.is_empty() {
                    return Err(ProtocolError::InvalidField {
                        field: "item_id",
                        reason: "must not be empty".into(),
                    });
                }
                Ok(vec![json!({
                    "type": self.truncate_type(),
                    "item_id": item_id,
                    "content_index": content_index,
                    "audio_end_ms": audio_end_ms,
                })])
            }
            RealtimeClientEvent::ToolResult { call_id, output } => {
                if call_id.is_empty() {
                    return Err(ProtocolError::InvalidField {
                        field: "call_id",
                        reason: "must not be empty".into(),
                    });
                }
                match self.provider {
                    RealtimeProvider::SeedRealtime => Ok(vec![
                        json!({
                            "type": "tool.result",
                            "call_id": call_id,
                            "output": output,
                        }),
                        json!({"type": "response.create"}),
                    ]),
                    _ => Ok(vec![
                        json!({
                            "type": "conversation.item.create",
                            "item": {
                                "type": "function_call_output",
                                "call_id": call_id,
                                "output": output,
                            },
                        }),
                        json!({"type": "response.create"}),
                    ]),
                }
            }
        }
    }

    fn decode(&mut self, frame: &str) -> Result<Vec<RealtimeEvent>, ProtocolError> {
        let value: Value =
            serde_json::from_str(frame).map_err(|e| ProtocolError::InvalidJson(e.to_string()))?;
        if !value.is_object() {
            return Err(ProtocolError::InvalidJson(
                "expected a JSON object event".into(),
            ));
        }
        let mut out = Vec::new();
        self.decode_value(&value, &mut out)?;
        Ok(out)
    }

    fn reset(&mut self) {
        self.user_partials.clear();
        self.assistant_partials.clear();
        self.pending_calls.clear();
        self.emitted_calls.clear();
        self.last_call_id = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::realtime::event::RealtimeTool;

    fn codec(provider: RealtimeProvider) -> ProviderCodec {
        ProviderCodec::new(provider)
    }

    #[test]
    fn base64_roundtrip_and_bounds() {
        for len in 0..20usize {
            let data: Vec<u8> = (0..len as u8).collect();
            let encoded = base64_encode(&data);
            assert_eq!(base64_decode(&encoded, 64).unwrap(), data);
        }
        assert_eq!(base64_encode(&[0xfb, 0xff]), "+/8=");
        assert!(matches!(
            base64_decode("***", 10),
            Err(ProtocolError::InvalidAudio(_))
        ));
        assert!(matches!(
            base64_decode("AAAA", 2),
            Err(ProtocolError::AudioTooLarge { .. })
        ));
        assert!(base64_decode("AA=A", 10).is_err());
        assert!(base64_decode("A", 10).is_err());
    }

    #[test]
    fn session_config_encoding_per_provider() {
        let cfg = RealtimeSessionConfig::new("test-model")
            .with_voice("alloy")
            .with_instructions("be brief")
            .with_transcription_model("stt-model")
            .with_tools([RealtimeTool::new("click", json!({"type": "object"}))
                .with_description("click target")]);
        for provider in RealtimeProvider::ALL {
            let mut c = codec(provider);
            let frames = c
                .encode(&RealtimeClientEvent::SessionUpdate {
                    session: cfg.clone(),
                })
                .unwrap();
            assert_eq!(frames.len(), 1);
            let frame = &frames[0];
            let expected_type = if provider == RealtimeProvider::SeedRealtime {
                "session.config"
            } else {
                "session.update"
            };
            assert_eq!(frame["type"], expected_type);
            let session = &frame["session"];
            assert_eq!(session["model"], "test-model");
            assert_eq!(session["voice"], "alloy");
            assert_eq!(session["instructions"], "be brief");
            assert_eq!(session["input_audio_format"], "pcm16");
            assert_eq!(session["output_audio_format"], "pcm16");
            assert_eq!(session["turn_detection"]["type"], "server_vad");
            assert_eq!(session["turn_detection"]["prefix_padding_ms"], 500);
            assert_eq!(session["input_audio_transcription"]["model"], "stt-model");
            assert_eq!(session["tools"][0]["type"], "function");
            assert_eq!(session["tools"][0]["name"], "click");
            assert_eq!(session["tools"][0]["parameters"]["type"], "object");
            if provider != RealtimeProvider::OpenAiRealtime {
                assert!(session["modalities"].is_array());
            }
        }
    }

    #[test]
    fn client_events_encode_expected_shapes() {
        let pcm = vec![1u8, 0, 2, 0, 3, 0];
        for provider in RealtimeProvider::ALL {
            let mut c = codec(provider);
            let seed = provider == RealtimeProvider::SeedRealtime;
            let append = c
                .encode(&RealtimeClientEvent::AudioAppend { pcm: pcm.clone() })
                .unwrap();
            assert_eq!(
                append[0]["type"],
                if seed {
                    "audio.input.append"
                } else {
                    "input_audio_buffer.append"
                }
            );
            assert_eq!(
                base64_decode(append[0]["audio"].as_str().unwrap(), 64).unwrap(),
                pcm
            );
            let commit = c.encode(&RealtimeClientEvent::AudioCommit).unwrap();
            assert_eq!(
                commit[0]["type"],
                if seed {
                    "audio.input.commit"
                } else {
                    "input_audio_buffer.commit"
                }
            );
            assert_eq!(
                c.encode(&RealtimeClientEvent::ResponseCreate).unwrap()[0]["type"],
                "response.create"
            );
            assert_eq!(
                c.encode(&RealtimeClientEvent::ResponseCancel).unwrap()[0]["type"],
                "response.cancel"
            );
            let truncate = c
                .encode(&RealtimeClientEvent::ItemTruncate {
                    item_id: "item-1".into(),
                    content_index: 0,
                    audio_end_ms: 120,
                })
                .unwrap();
            assert_eq!(
                truncate[0]["type"],
                if seed {
                    "audio.output.truncate"
                } else {
                    "conversation.item.truncate"
                }
            );
            assert_eq!(truncate[0]["item_id"], "item-1");
            assert_eq!(truncate[0]["audio_end_ms"], 120);
            let tool = c
                .encode(&RealtimeClientEvent::ToolResult {
                    call_id: "call-1".into(),
                    output: "ok".into(),
                })
                .unwrap();
            assert_eq!(tool.len(), 2);
            assert_eq!(tool[1]["type"], "response.create");
            if seed {
                assert_eq!(tool[0]["type"], "tool.result");
                assert_eq!(tool[0]["call_id"], "call-1");
            } else {
                assert_eq!(tool[0]["type"], "conversation.item.create");
                assert_eq!(tool[0]["item"]["type"], "function_call_output");
            }
        }
        let mut c = codec(RealtimeProvider::OpenAiRealtime);
        assert!(matches!(
            c.encode(&RealtimeClientEvent::AudioAppend { pcm: vec![1] }),
            Err(ProtocolError::InvalidAudio(_))
        ));
        assert!(matches!(
            c.encode(&RealtimeClientEvent::AudioAppend { pcm: vec![] }),
            Err(ProtocolError::InvalidAudio(_))
        ));
        assert!(matches!(
            c.encode(&RealtimeClientEvent::ItemTruncate {
                item_id: String::new(),
                content_index: 0,
                audio_end_ms: 0
            }),
            Err(ProtocolError::InvalidField { .. })
        ));
    }

    #[test]
    fn openai_decodes_audio_vad_transcripts_tool_and_errors() {
        let mut c = codec(RealtimeProvider::OpenAiRealtime);
        let events = c
            .decode(
                r#"{"type":"session.created","session":{"id":"sess-1","model":"gpt-realtime"}}"#,
            )
            .unwrap();
        assert_eq!(
            events,
            vec![RealtimeEvent::SessionCreated {
                session_id: Some("sess-1".into()),
                model: Some("gpt-realtime".into())
            }]
        );
        assert_eq!(
            c.decode(r#"{"type":"input_audio_buffer.speech_started"}"#)
                .unwrap(),
            vec![RealtimeEvent::SpeechStarted]
        );
        assert_eq!(
            c.decode(r#"{"type":"input_audio_buffer.speech_stopped"}"#)
                .unwrap(),
            vec![RealtimeEvent::SpeechStopped]
        );
        let p1 = c
            .decode(r#"{"type":"conversation.item.input_audio_transcription.delta","item_id":"u1","delta":"hel"}"#)
            .unwrap();
        assert_eq!(
            p1,
            vec![RealtimeEvent::UserTranscript {
                text: "hel".into(),
                is_final: false
            }]
        );
        let p2 = c
            .decode(r#"{"type":"conversation.item.input_audio_transcription.delta","item_id":"u1","delta":"lo"}"#)
            .unwrap();
        assert_eq!(
            p2,
            vec![RealtimeEvent::UserTranscript {
                text: "hello".into(),
                is_final: false
            }]
        );
        let done = c
            .decode(r#"{"type":"conversation.item.input_audio_transcription.completed","item_id":"u1","transcript":"hello"}"#)
            .unwrap();
        assert_eq!(
            done,
            vec![RealtimeEvent::UserTranscript {
                text: "hello".into(),
                is_final: true
            }]
        );

        let audio = c
            .decode(
                r#"{"type":"response.audio.delta","response_id":"r1","item_id":"a1","delta":"AQIDBA=="}"#,
            )
            .unwrap();
        assert_eq!(
            audio,
            vec![RealtimeEvent::AudioDelta {
                bytes: vec![1, 2, 3, 4],
                response_id: Some("r1".into()),
                item_id: Some("a1".into())
            }]
        );
        // GA alias.
        assert_eq!(
            c.decode(r#"{"type":"response.output_audio.done","response_id":"r1"}"#)
                .unwrap(),
            vec![RealtimeEvent::AudioDone {
                response_id: Some("r1".into()),
                item_id: None
            }]
        );
        assert_eq!(
            c.decode(r#"{"type":"response.audio_transcript.delta","item_id":"a1","delta":"hi"}"#)
                .unwrap(),
            vec![RealtimeEvent::AssistantTranscript {
                text: "hi".into(),
                is_final: false
            }]
        );
        assert_eq!(
            c.decode(r#"{"type":"response.audio_transcript.done","item_id":"a1","transcript":"hi there"}"#)
                .unwrap(),
            vec![RealtimeEvent::AssistantTranscript {
                text: "hi there".into(),
                is_final: true
            }]
        );
        assert_eq!(
            c.decode(r#"{"type":"response.created","response":{"id":"r1"}}"#)
                .unwrap(),
            vec![RealtimeEvent::ResponseStarted {
                response_id: Some("r1".into())
            }]
        );
        assert_eq!(
            c.decode(r#"{"type":"response.done","response":{"id":"r1","status":"completed"}}"#)
                .unwrap(),
            vec![RealtimeEvent::ResponseDone {
                response_id: Some("r1".into()),
                status: Some("completed".into())
            }]
        );

        // Function call stream.
        let added = c
            .decode(
                r#"{"type":"response.output_item.added","item":{"type":"function_call","call_id":"c1","name":"click","arguments":""}}"#,
            )
            .unwrap();
        assert_eq!(
            added,
            vec![RealtimeEvent::ToolCallDelta {
                call_id: "c1".into(),
                name: Some("click".into()),
                arguments_delta: String::new()
            }]
        );
        let delta = c
            .decode(r#"{"type":"response.function_call_arguments.delta","delta":"{\"x\":1}"}"#)
            .unwrap();
        assert_eq!(
            delta,
            vec![RealtimeEvent::ToolCallDelta {
                call_id: "c1".into(),
                name: Some("click".into()),
                arguments_delta: "{\"x\":1}".into()
            }]
        );
        let done_args = c
            .decode(
                r#"{"type":"response.function_call_arguments.done","call_id":"c1","arguments":"{\"x\":1}"}"#,
            )
            .unwrap();
        assert_eq!(
            done_args,
            vec![RealtimeEvent::ToolCall {
                call_id: "c1".into(),
                name: "click".into(),
                arguments: "{\"x\":1}".into()
            }]
        );
        // Duplicate item.done is suppressed.
        assert!(c
            .decode(r#"{"type":"response.output_item.done","item":{"type":"function_call","call_id":"c1","name":"click","arguments":"{\"x\":1}"}}"#)
            .unwrap()
            .is_empty());

        assert_eq!(
            c.decode(r#"{"type":"error","error":{"code":"bad","message":"oops"}}"#)
                .unwrap(),
            vec![RealtimeEvent::Error {
                code: Some("bad".into()),
                message: "oops".into()
            }]
        );
        assert_eq!(
            c.decode(r#"{"type":"conversation.item.truncated"}"#)
                .unwrap(),
            vec![RealtimeEvent::Interrupted {
                reason: InterruptReason::Server
            }]
        );
        // Unknown events are ignored; malformed JSON is an error.
        assert!(c
            .decode(r#"{"type":"rate_limits.updated"}"#)
            .unwrap()
            .is_empty());
        assert!(matches!(
            c.decode("{not json"),
            Err(ProtocolError::InvalidJson(_))
        ));
        assert!(matches!(
            c.decode(r#"{"no_type":true}"#),
            Err(ProtocolError::MissingField("type"))
        ));
    }

    #[test]
    fn seed_dialect_decodes_and_qwen_accepts_aliases() {
        let mut seed = codec(RealtimeProvider::SeedRealtime);
        assert_eq!(
            seed.decode(r#"{"type":"vad.speech_started"}"#).unwrap(),
            vec![RealtimeEvent::SpeechStarted]
        );
        assert_eq!(
            seed.decode(
                r#"{"type":"transcript.partial","role":"user","item_id":"u9","delta":"go"}"#
            )
            .unwrap(),
            vec![RealtimeEvent::UserTranscript {
                text: "go".into(),
                is_final: false
            }]
        );
        assert_eq!(
            seed.decode(
                r#"{"type":"transcript.partial","role":"user","item_id":"u9","delta":" back"}"#
            )
            .unwrap(),
            vec![RealtimeEvent::UserTranscript {
                text: "go back".into(),
                is_final: false
            }]
        );
        assert_eq!(
            seed.decode(
                r#"{"type":"transcript.final","role":"user","item_id":"u9","text":"go back"}"#
            )
            .unwrap(),
            vec![RealtimeEvent::UserTranscript {
                text: "go back".into(),
                is_final: true
            }]
        );
        assert_eq!(
            seed.decode(
                r#"{"type":"audio.output.delta","delta":"AQI=","response_id":"r","item_id":"i"}"#
            )
            .unwrap(),
            vec![RealtimeEvent::AudioDelta {
                bytes: vec![1, 2],
                response_id: Some("r".into()),
                item_id: Some("i".into())
            }]
        );
        assert_eq!(
            seed.decode(r#"{"type":"tool.call.delta","call_id":"k1","name":"open","delta":"x"}"#)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            seed.decode(r#"{"type":"tool.call","call_id":"k1","name":"open","arguments":"{}"}"#)
                .unwrap(),
            vec![RealtimeEvent::ToolCall {
                call_id: "k1".into(),
                name: "open".into(),
                arguments: "{}".into()
            }]
        );
        assert_eq!(
            seed.decode(r#"{"type":"interrupt","reason":"barge_in"}"#)
                .unwrap(),
            vec![RealtimeEvent::Interrupted {
                reason: InterruptReason::BargeIn
            }]
        );

        let mut qwen = codec(RealtimeProvider::QwenDirect);
        assert_eq!(
            qwen.decode(r#"{"type":"session.config.ack","session":{"id":"q","model":"qwen"}}"#)
                .unwrap(),
            vec![RealtimeEvent::SessionCreated {
                session_id: Some("q".into()),
                model: Some("qwen".into())
            }]
        );
        assert_eq!(
            qwen.decode(r#"{"type":"response.output_audio.delta","delta":"AQ=="}"#)
                .unwrap(),
            vec![RealtimeEvent::AudioDelta {
                bytes: vec![1],
                response_id: None,
                item_id: None
            }]
        );
        let mut small =
            ProviderCodec::new(RealtimeProvider::OpenAiRealtime).with_max_audio_chunk_bytes(2);
        assert!(matches!(
            small.decode(r#"{"type":"response.audio.delta","delta":"AQIDBA=="}"#),
            Err(ProtocolError::AudioTooLarge { .. })
        ));
    }

    #[test]
    fn codec_reset_clears_partial_state() {
        let mut c = codec(RealtimeProvider::OpenAiRealtime);
        let _ = c
            .decode(r#"{"type":"response.audio_transcript.delta","item_id":"a","delta":"old"}"#)
            .unwrap();
        c.reset();
        let done = c
            .decode(r#"{"type":"response.audio_transcript.done","item_id":"a"}"#)
            .unwrap();
        assert_eq!(
            done,
            vec![RealtimeEvent::AssistantTranscript {
                text: String::new(),
                is_final: true
            }]
        );
    }
}
