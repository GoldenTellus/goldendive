//! Versioned channel JSON/query parsing, validation and response shaping.
use serde_json::{json, Map, Value};

use crate::channel::query::{label, parse_query};
use crate::channel::tools::is_delegate_tool;
use crate::channel::types::{
    AttachedChannel, ChannelConfig, ChannelError, ChannelStatus, ChannelType, CHANNEL_ATTACH_PATH,
    CHANNEL_CALL_PATH, CHANNEL_PROTOCOL, CHANNEL_TOOLS_PATH, MAX_BRIDGE_CHARS, MAX_CLIENT_CHARS,
    MAX_MODEL_CHARS,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachRequest {
    pub channel_type: ChannelType,
    pub client: Option<String>,
    pub bridge_id: Option<String>,
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CallRequest {
    pub channel_id: Option<String>,
    pub handle: Option<String>,
    pub name: String,
    pub arguments: Value,
    pub timeout_ms: Option<u64>,
    pub run_id: Option<String>,
}

/// Parse `POST /channel/attach` JSON body (strict, versioned, fail-closed).
pub fn parse_attach_value(body: &Value) -> Result<AttachRequest, ChannelError> {
    let object = body
        .as_object()
        .ok_or_else(|| ChannelError::invalid("body must be a JSON object"))?;
    const ALLOWED: &[&str] = &["version", "type", "client", "bridge_id", "model"];
    reject_unknown(object, ALLOWED)?;
    check_version(object.get("version"))?;
    let channel_type = parse_type(object.get("type"))?;
    Ok(AttachRequest {
        channel_type,
        client: optional_text(object.get("client"), "client", MAX_CLIENT_CHARS)?,
        bridge_id: optional_text(object.get("bridge_id"), "bridge_id", MAX_BRIDGE_CHARS)?,
        model: optional_text(object.get("model"), "model", MAX_MODEL_CHARS)?,
    })
}

/// Parse `GET /channel/attach?...` query used by the SSE attach stream.
pub fn parse_attach_query(query: Option<&str>) -> Result<AttachRequest, ChannelError> {
    let fields = parse_query(query)?;
    const ALLOWED: &[&str] = &["version", "type", "client", "bridge_id", "model"];
    for key in fields.keys() {
        if !ALLOWED.contains(&key.as_str()) {
            return Err(ChannelError::invalid(format!(
                "{}: unknown field",
                label(key)
            )));
        }
    }
    let get = |key: &str| fields.get(key).map(|v| Value::String(v.clone()));
    let version = get("version");
    check_version(version.as_ref())?;
    let ty = get("type");
    let channel_type = parse_type(ty.as_ref())?;
    Ok(AttachRequest {
        channel_type,
        client: optional_text(get("client").as_ref(), "client", MAX_CLIENT_CHARS)?,
        bridge_id: optional_text(get("bridge_id").as_ref(), "bridge_id", MAX_BRIDGE_CHARS)?,
        model: optional_text(get("model").as_ref(), "model", MAX_MODEL_CHARS)?,
    })
}

/// Parse `GET /channel/tools?version=...` query (version optional, mismatch rejected).
pub fn parse_tools_query(query: Option<&str>) -> Result<(), ChannelError> {
    let fields = parse_query(query)?;
    for key in fields.keys() {
        if key != "version" {
            return Err(ChannelError::invalid(format!(
                "{}: unknown field",
                label(key)
            )));
        }
    }
    if let Some(version) = fields.get("version") {
        check_version(Some(&Value::String(version.clone())))?;
    }
    Ok(())
}

/// Parse `POST /channel/call` JSON body (strict, versioned, fail-closed).
pub fn parse_call_value(body: &Value, config: &ChannelConfig) -> Result<CallRequest, ChannelError> {
    let object = body
        .as_object()
        .ok_or_else(|| ChannelError::invalid("body must be a JSON object"))?;
    const ALLOWED: &[&str] = &[
        "version",
        "channel_id",
        "handle",
        "name",
        "arguments",
        "timeout_ms",
        "run_id",
    ];
    reject_unknown(object, ALLOWED)?;
    check_version(object.get("version"))?;
    let name = required_text(object.get("name"), "name", 64)?;
    if !is_delegate_tool(&name) {
        return Err(ChannelError::invalid("name: unknown channel tool"));
    }
    let arguments = match object.get("arguments") {
        None | Some(Value::Null) => json!({}),
        Some(Value::Object(map)) => Value::Object(map.clone()),
        Some(_) => return Err(ChannelError::invalid("arguments: expected an object")),
    };
    let channel_id = optional_text(object.get("channel_id"), "channel_id", 64)?;
    let handle = optional_text(object.get("handle"), "handle", 128)?;
    if channel_id.is_some() != handle.is_some() {
        return Err(ChannelError::invalid(
            "channel_id and handle must be provided together",
        ));
    }
    let timeout_ms = match object.get("timeout_ms") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let millis = value
                .as_u64()
                .ok_or_else(|| ChannelError::invalid("timeout_ms: expected an integer"))?;
            let max = config.max_call_timeout.as_millis() as u64;
            if millis == 0 || millis > max {
                return Err(ChannelError::invalid(format!(
                    "timeout_ms: must be between 1 and {max}"
                )));
            }
            Some(millis)
        }
    };
    let run_id = optional_text(object.get("run_id"), "run_id", 128)?;
    let request = CallRequest {
        channel_id,
        handle,
        name,
        arguments,
        timeout_ms,
        run_id,
    };
    validate_call_request(&request, config)?;
    Ok(request)
}

/// Re-validate a directly constructed [`CallRequest`] at the hub boundary.
pub fn validate_call_request(
    request: &CallRequest,
    config: &ChannelConfig,
) -> Result<(), ChannelError> {
    if !is_delegate_tool(&request.name) {
        return Err(ChannelError::invalid("name: unknown channel tool"));
    }
    if !request.arguments.is_object() {
        return Err(ChannelError::invalid("arguments: expected an object"));
    }
    let encoded_len = request.arguments.to_string().len();
    if encoded_len > config.max_tool_args_bytes {
        return Err(ChannelError::new(
            413,
            "payload_too_large",
            "arguments: tool arguments exceed the channel size limit",
        ));
    }
    if let Some(millis) = request.timeout_ms {
        let max = config.max_call_timeout.as_millis() as u64;
        if millis == 0 || millis > max {
            return Err(ChannelError::invalid(format!(
                "timeout_ms: must be between 1 and {max}"
            )));
        }
    }
    Ok(())
}

pub fn attach_response(attached: &AttachedChannel, backend_mode: &'static str) -> Value {
    json!({
        "protocol": CHANNEL_PROTOCOL,
        "version": CHANNEL_PROTOCOL,
        "channel_id": attached.status.channel_id,
        "handle": attached.handle,
        "backend": backend_mode,
        "channel": attached.status.to_json(),
        "endpoints": {
            "tools": CHANNEL_TOOLS_PATH,
            "call": CHANNEL_CALL_PATH,
            "events": CHANNEL_ATTACH_PATH,
        },
    })
}

pub fn status_response(status: &ChannelStatus) -> Value {
    json!({"protocol": CHANNEL_PROTOCOL, "channel": status.to_json()})
}

fn reject_unknown(object: &Map<String, Value>, allowed: &[&str]) -> Result<(), ChannelError> {
    for key in object.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(ChannelError::invalid(format!(
                "{}: unknown field",
                label(key)
            )));
        }
    }
    Ok(())
}

fn check_version(value: Option<&Value>) -> Result<(), ChannelError> {
    let Some(value) = value else {
        return Err(ChannelError::invalid("version: is required"));
    };
    let Some(version) = value.as_str() else {
        return Err(ChannelError::invalid("version: expected a string"));
    };
    if version != CHANNEL_PROTOCOL {
        return Err(ChannelError::new(
            400,
            "channel_version_mismatch",
            format!("unsupported channel protocol version; expected {CHANNEL_PROTOCOL}"),
        ));
    }
    Ok(())
}

fn parse_type(value: Option<&Value>) -> Result<ChannelType, ChannelError> {
    let Some(value) = value else {
        return Err(ChannelError::invalid("type: is required"));
    };
    let Some(text) = value.as_str() else {
        return Err(ChannelError::invalid("type: expected a string"));
    };
    ChannelType::parse(text).ok_or_else(|| {
        ChannelError::new(
            400,
            "unknown_channel_type",
            "type must be claude-code or antigravity; OpenCode/Codex and other agents are external MCP clients, not channels",
        )
    })
}

fn required_text(value: Option<&Value>, key: &str, max: usize) -> Result<String, ChannelError> {
    let Some(value) = value else {
        return Err(ChannelError::invalid(format!("{key}: is required")));
    };
    let Some(text) = value.as_str() else {
        return Err(ChannelError::invalid(format!("{key}: expected a string")));
    };
    let text = text.trim();
    if text.is_empty() {
        return Err(ChannelError::invalid(format!("{key}: must not be empty")));
    }
    if text.chars().any(char::is_control) || text.chars().count() > max {
        return Err(ChannelError::invalid(format!(
            "{key}: must be at most {max} printable characters"
        )));
    }
    Ok(text.to_string())
}

fn optional_text(
    value: Option<&Value>,
    key: &str,
    max: usize,
) -> Result<Option<String>, ChannelError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(_) => required_text(value, key, max).map(Some),
    }
}
