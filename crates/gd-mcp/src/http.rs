//! Pure HTTP request/response mapping for MCP Streamable HTTP.
//!
//! The stateless `POST /mcp` JSON-RPC path shared with [`McpServer`] lives here.
//! Stateful Streamable HTTP (SSE `GET /mcp`, `Mcp-Session-Id` sessions and
//! `DELETE /mcp`) is layered on top in [`crate::endpoint`]; this module remains
//! pure and rejects non-POST `/mcp` requests with `405` + `Allow: POST`.
use serde_json::Value;

use crate::jsonrpc::{error, RpcError, INVALID_REQUEST, PARSE_ERROR};
use crate::server::McpServer;

pub const MCP_PATH: &str = "/mcp";
/// Maximum accepted request body size (1 MiB).
pub const MAX_HTTP_BODY_BYTES: usize = 1024 * 1024;
/// Maximum number of request headers accepted.
pub const MAX_HTTP_HEADERS: usize = 100;
/// Maximum total byte size of all request header names and values.
pub const MAX_HTTP_HEADER_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    /// Case-insensitive response header lookup.
    pub fn header(&self, name: &str) -> Option<&str> {
        header_value(&self.headers, name)
    }

    /// Serialize as an HTTP/1.1 response, adding `Content-Length` if absent.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(
            format!(
                "HTTP/1.1 {} {}\r\n",
                self.status,
                reason_phrase(self.status)
            )
            .as_bytes(),
        );
        for (name, value) in &self.headers {
            out.extend(name.bytes().filter(|b| !matches!(b, b'\r' | b'\n')));
            out.extend_from_slice(b": ");
            out.extend(value.bytes().filter(|b| !matches!(b, b'\r' | b'\n')));
            out.extend_from_slice(b"\r\n");
        }
        if self.header("content-length").is_none() {
            out.extend_from_slice(format!("Content-Length: {}\r\n", self.body.len()).as_bytes());
        }
        out.extend_from_slice(b"\r\n");
        out.extend_from_slice(&self.body);
        out
    }
}

/// Look up the first header whose name matches `name` ASCII case-insensitively.
pub fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

pub fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        406 => "Not Acceptable",
        408 => "Request Timeout",
        409 => "Conflict",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        _ => "Unknown",
    }
}

pub(crate) fn headers_bounded(headers: &[(String, String)]) -> bool {
    if headers.len() > MAX_HTTP_HEADERS {
        return false;
    }
    let mut total = 0usize;
    for (name, value) in headers {
        total = total.saturating_add(name.len()).saturating_add(value.len());
        if total > MAX_HTTP_HEADER_BYTES {
            return false;
        }
    }
    true
}

pub(crate) fn content_type_ok(headers: &[(String, String)]) -> bool {
    header_value(headers, "content-type").is_some_and(|value| {
        value
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .eq_ignore_ascii_case("application/json")
    })
}

pub(crate) fn accept_ok(headers: &[(String, String)]) -> bool {
    accepts_media(headers, &["application/json", "text/event-stream"])
}

/// `GET /mcp` only offers an SSE stream (`text/event-stream` or `*/*`).
pub(crate) fn accept_sse_ok(headers: &[(String, String)]) -> bool {
    accepts_media(headers, &["text/event-stream"])
}

fn accepts_media(headers: &[(String, String)], media_types: &[&str]) -> bool {
    headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("accept"))
        .flat_map(|(_, value)| value.split(','))
        .any(|range| {
            let mut parts = range.split(';');
            let media = parts.next().unwrap_or("").trim();
            let q_zero = parts.any(|param| {
                let param = param.trim();
                param
                    .strip_prefix("q=")
                    .or_else(|| param.strip_prefix("Q="))
                    .and_then(|v| v.trim().parse::<f32>().ok())
                    .is_some_and(|q| q <= 0.0)
            });
            if q_zero {
                return false;
            }
            media_types
                .iter()
                .any(|want| media.eq_ignore_ascii_case(want))
                || media == "*/*"
        })
}

pub(crate) fn empty(status: u16) -> HttpResponse {
    HttpResponse {
        status,
        headers: vec![("Content-Length".into(), "0".into())],
        body: Vec::new(),
    }
}

pub(crate) fn json_response(status: u16, body: Vec<u8>) -> HttpResponse {
    HttpResponse {
        status,
        headers: vec![
            ("Content-Type".into(), "application/json".into()),
            ("Content-Length".into(), body.len().to_string()),
        ],
        body,
    }
}

/// Count headers matching `name` case-insensitively (duplicate check).
pub(crate) fn header_count(headers: &[(String, String)], name: &str) -> usize {
    headers
        .iter()
        .filter(|(key, _)| key.eq_ignore_ascii_case(name))
        .count()
}

pub(crate) fn response_status(output: &str) -> u16 {
    match serde_json::from_str::<Value>(output) {
        Ok(value) => match value.pointer("/error/code").and_then(Value::as_i64) {
            Some(PARSE_ERROR) | Some(INVALID_REQUEST) => 400,
            _ => 200,
        },
        Err(_) => 500,
    }
}

/// Map one HTTP request to a stateless MCP Streamable HTTP response.
///
/// `POST /mcp` accepts JSON-RPC 2.0 with `Content-Type: application/json`
/// (optional parameters such as `charset` are ignored) and an `Accept` header
/// offering `application/json`, `text/event-stream` or `*/*`. Notifications get
/// `202 Accepted` with no body; requests get `200 OK` with a JSON-RPC body
/// (`400` for parse/invalid-request errors). Bodies over 1 MiB return `413`;
/// too many/large headers return `431`. Other paths `404`; non-POST `/mcp` `405` + `Allow: POST`.
pub fn handle_http_request(
    server: &McpServer<'_>,
    method: &str,
    path: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> HttpResponse {
    if !headers_bounded(headers) {
        return empty(431);
    }
    if path != MCP_PATH {
        return empty(404);
    }
    if method != "POST" {
        let mut response = empty(405);
        response.headers.push(("Allow".into(), "POST".into()));
        return response;
    }
    if !content_type_ok(headers) {
        return empty(415);
    }
    if !accept_ok(headers) {
        return empty(406);
    }
    if body.len() > MAX_HTTP_BODY_BYTES {
        return empty(413);
    }
    let Ok(text) = std::str::from_utf8(body) else {
        let err = error(
            None,
            &RpcError::new(PARSE_ERROR, "request is not valid UTF-8"),
        );
        return json_response(400, err.to_string().into_bytes());
    };
    let Some(output) = server.handle_line(text) else {
        return empty(202);
    };
    let status = response_status(&output);
    if status == 500 {
        return empty(500);
    }
    json_response(status, output.into_bytes())
}
