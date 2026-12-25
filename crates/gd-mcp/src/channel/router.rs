//! HTTP routing for `/channel/attach`, `/channel/tools` and `/channel/call`.
use std::time::Duration;

use serde_json::{json, Value};

use crate::channel::hub::ChannelHub;
use crate::channel::protocol::{
    attach_response, parse_attach_query, parse_attach_value, parse_call_value, parse_tools_query,
};
use crate::channel::tools::tools_json;
use crate::channel::types::{
    ChannelError, CHANNEL_ATTACH_PATH, CHANNEL_CALL_PATH, CHANNEL_PROTOCOL, CHANNEL_TOOLS_PATH,
};
use crate::endpoint_stream::{HttpStream, StreamSource};
use crate::http::{
    accept_sse_ok, content_type_ok, empty, json_response, HttpResponse, MAX_HTTP_BODY_BYTES,
};

pub fn is_channel_path(path: &str) -> bool {
    let path = path.split('?').next().unwrap_or(path);
    match path.strip_prefix("/channel") {
        Some(rest) => rest.is_empty() || rest.starts_with('/'),
        None => false,
    }
}

/// Handle one known `/channel/*` control-plane request.
pub fn handle_channel_request(
    hub: &ChannelHub,
    method: &str,
    raw_path: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> HttpResponse {
    let (route, query) = match raw_path.split_once('?') {
        Some((route, query)) => (route, Some(query)),
        None => (raw_path, None),
    };
    match route {
        CHANNEL_ATTACH_PATH => match method {
            "POST" => handle_attach(hub, headers, body),
            "GET" => ChannelError::new(
                406,
                "sse_required",
                "GET /channel/attach requires Accept: text/event-stream",
            )
            .to_response(),
            _ => method_not_allowed("GET, POST"),
        },
        CHANNEL_TOOLS_PATH => {
            if method != "GET" {
                return method_not_allowed("GET");
            }
            match parse_tools_query(query) {
                Ok(()) => ok_json(tools_json()),
                Err(error) => error.to_response(),
            }
        }
        CHANNEL_CALL_PATH => {
            if method != "POST" {
                return method_not_allowed("POST");
            }
            handle_call(hub, headers, body)
        }
        _ => not_implemented(route),
    }
}

/// Build the SSE stream for `GET /channel/attach` (auth/origin already done).
pub fn handle_channel_attach_sse(
    hub: &ChannelHub,
    headers: &[(String, String)],
    query: Option<&str>,
    keep_alive: Duration,
) -> Result<HttpStream, ChannelError> {
    if !accept_sse_ok(headers) {
        return Err(ChannelError::new(
            406,
            "sse_required",
            "GET /channel/attach requires Accept: text/event-stream",
        ));
    }
    let request = parse_attach_query(query)?;
    let (subscription, _attached) = hub.attach_stream(request)?;
    let headers = vec![
        ("Content-Type".into(), "text/event-stream".into()),
        ("Cache-Control".into(), "no-cache".into()),
        ("Connection".into(), "keep-alive".into()),
        ("X-Content-Type-Options".into(), "nosniff".into()),
    ];
    Ok(HttpStream {
        headers,
        source: StreamSource::Channel(subscription),
        keep_alive,
    })
}

fn handle_attach(hub: &ChannelHub, headers: &[(String, String)], body: &[u8]) -> HttpResponse {
    let parsed = parse_json_object(headers, body).and_then(|value| parse_attach_value(&value));
    match parsed.and_then(|request| hub.attach(request)) {
        Ok(attached) => ok_json(attach_response(&attached, hub.backend_mode())),
        Err(error) => error.to_response(),
    }
}

fn handle_call(hub: &ChannelHub, headers: &[(String, String)], body: &[u8]) -> HttpResponse {
    let parsed =
        parse_json_object(headers, body).and_then(|value| parse_call_value(&value, hub.config()));
    match parsed.and_then(|request| hub.call(request)) {
        Ok(result) => json_response(result.status(), result.to_json().to_string().into_bytes()),
        Err(error) => error.to_response(),
    }
}

fn parse_json_object(headers: &[(String, String)], body: &[u8]) -> Result<Value, ChannelError> {
    if !content_type_ok(headers) {
        return Err(ChannelError::new(
            415,
            "unsupported_media_type",
            "Content-Type must be application/json",
        ));
    }
    if body.len() > MAX_HTTP_BODY_BYTES {
        return Err(ChannelError::new(
            413,
            "payload_too_large",
            "request body is too large",
        ));
    }
    let value: Value = serde_json::from_slice(body)
        .map_err(|_| ChannelError::invalid("body must be valid JSON"))?;
    if !value.is_object() {
        return Err(ChannelError::invalid("body must be a JSON object"));
    }
    Ok(value)
}

fn ok_json(value: Value) -> HttpResponse {
    json_response(200, value.to_string().into_bytes())
}

fn method_not_allowed(allow: &str) -> HttpResponse {
    let mut response = empty(405);
    response.headers.push(("Allow".into(), allow.into()));
    response
}

fn not_implemented(route: &str) -> HttpResponse {
    let route: String = route
        .chars()
        .filter(|c| !c.is_control())
        .take(256)
        .collect();
    json_response(
        501,
        json!({
            "error": {
                "code": "not_implemented",
                "message": "control-plane route is not implemented in this build",
                "route": route,
                "protocol": CHANNEL_PROTOCOL,
            }
        })
        .to_string()
        .into_bytes(),
    )
}
