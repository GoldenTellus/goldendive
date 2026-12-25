//! MCP method handlers for the stateful Streamable HTTP endpoint.
use serde_json::Value;

use crate::endpoint::{method_not_allowed, HttpAction, HttpState, HttpStream};
use crate::endpoint_stream::StreamSource;
use crate::http::{
    accept_ok, accept_sse_ok, content_type_ok, empty, header_count, header_value, json_response,
    response_status, HttpResponse, MAX_HTTP_BODY_BYTES,
};
use crate::jsonrpc::{error, RpcError, INVALID_REQUEST, PARSE_ERROR};
use crate::policy::SessionPolicy;
use crate::registry::CallIdentity;
use crate::server::McpServer;
use crate::session::SessionError;
use crate::sse::parse_last_event_id;

pub(crate) fn handle_post(
    server: &McpServer<'_>,
    state: &HttpState,
    headers: &[(String, String)],
    body: &[u8],
    identity: &CallIdentity,
) -> HttpResponse {
    if !content_type_ok(headers) {
        return empty(415);
    }
    if !accept_ok(headers) {
        return empty(406);
    }
    if body.len() > MAX_HTTP_BODY_BYTES {
        return empty(413);
    }
    let policy = state.policy.session_policy;
    let session_header = match single_session_header(headers) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut existing_session = None;
    if policy != SessionPolicy::Stateless {
        if let Some(id) = session_header {
            match state.sessions.validate(id) {
                Ok(info) => existing_session = Some(info.id),
                Err(SessionError::NotFound | SessionError::Expired) => return empty(404),
                Err(_) => return empty(503),
            }
        }
    }
    let peek = peek_request_method(body);
    if policy == SessionPolicy::Required && session_header.is_none() {
        if let Some((method, _)) = &peek {
            if method != "initialize" {
                return rpc_error(400, INVALID_REQUEST, "Mcp-Session-Id header is required");
            }
        }
    }
    let Ok(text) = std::str::from_utf8(body) else {
        let payload = error(
            None,
            &RpcError::new(PARSE_ERROR, "request is not valid UTF-8"),
        );
        return json_response(400, payload.to_string().into_bytes());
    };
    let Some(output) = server.handle_line_with_identity(text, identity) else {
        return empty(202);
    };
    let status = response_status(&output);
    if status == 500 {
        return empty(500);
    }
    let mut response = json_response(status, output.clone().into_bytes());
    if status == 200 && policy != SessionPolicy::Stateless {
        if let Some((method, has_id)) = peek {
            if method == "initialize" && has_id && is_success(&output) {
                let id = match existing_session {
                    Some(id) => id,
                    None => match state.sessions.create_session() {
                        Ok(id) => id,
                        Err(_) => return empty(503),
                    },
                };
                response.headers.push(("Mcp-Session-Id".into(), id));
            }
        }
    }
    response
}

pub(crate) fn handle_get(state: &HttpState, headers: &[(String, String)]) -> HttpAction {
    if state.policy.session_policy == SessionPolicy::Stateless {
        return HttpAction::Response(method_not_allowed("POST"));
    }
    if !accept_sse_ok(headers) {
        return HttpAction::Response(empty(406));
    }
    let id = match single_session_header(headers) {
        Ok(Some(id)) => id,
        Ok(None) => {
            return HttpAction::Response(rpc_error(
                400,
                INVALID_REQUEST,
                "Mcp-Session-Id header is required for GET",
            ))
        }
        Err(response) => return HttpAction::Response(response),
    };
    if let Err(err) = state.sessions.validate(id) {
        return HttpAction::Response(session_error_response(err));
    }
    let last = parse_last_event_id(header_value(headers, "last-event-id"));
    match state.sessions.subscribe(id, last) {
        Ok(subscription) => HttpAction::Stream(Box::new(HttpStream {
            headers: vec![
                ("Content-Type".into(), "text/event-stream".into()),
                ("Cache-Control".into(), "no-cache".into()),
                (
                    "Connection".into(),
                    if state.policy.keep_alive {
                        "keep-alive"
                    } else {
                        "close"
                    }
                    .into(),
                ),
                ("X-Content-Type-Options".into(), "nosniff".into()),
            ],
            source: StreamSource::Session(subscription),
            keep_alive: state.policy.sse_keep_alive,
        })),
        Err(err) => HttpAction::Response(session_error_response(err)),
    }
}

pub(crate) fn handle_delete(state: &HttpState, headers: &[(String, String)]) -> HttpResponse {
    if state.policy.session_policy == SessionPolicy::Stateless {
        return method_not_allowed("POST");
    }
    let id = match single_session_header(headers) {
        Ok(Some(id)) => id,
        Ok(None) => {
            return rpc_error(
                400,
                INVALID_REQUEST,
                "Mcp-Session-Id header is required for DELETE",
            )
        }
        Err(response) => return response,
    };
    match state.sessions.delete_session(id) {
        Ok(()) => empty(200),
        Err(err) => session_error_response(err),
    }
}

fn single_session_header(headers: &[(String, String)]) -> Result<Option<&str>, HttpResponse> {
    if header_count(headers, "mcp-session-id") > 1 {
        return Err(rpc_error(
            400,
            INVALID_REQUEST,
            "duplicate Mcp-Session-Id header",
        ));
    }
    Ok(header_value(headers, "mcp-session-id"))
}

pub(crate) fn rpc_error(status: u16, code: i64, message: &str) -> HttpResponse {
    json_response(
        status,
        error(None, &RpcError::new(code, message))
            .to_string()
            .into_bytes(),
    )
}

fn session_error_response(err: SessionError) -> HttpResponse {
    match err {
        SessionError::NotFound | SessionError::Expired => empty(404),
        SessionError::TooManyStreams => {
            let mut response = empty(429);
            response.headers.push(("Retry-After".into(), "1".into()));
            response
        }
        SessionError::Limit => empty(503),
    }
}

/// Extract `(method, has_id)` from a JSON-RPC body without dispatching it.
fn peek_request_method(body: &[u8]) -> Option<(String, bool)> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let object = value.as_object()?;
    let method = object.get("method")?.as_str()?.to_string();
    Some((method, object.contains_key("id")))
}

fn is_success(output: &str) -> bool {
    serde_json::from_str::<Value>(output)
        .ok()
        .is_some_and(|value| value.get("result").is_some() && value.get("error").is_none())
}
