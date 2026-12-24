use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const CONTRACT: &str = "gd-ref.v1";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hello {
    pub v: String,
    pub event: String,
    pub language: String,
    #[serde(rename = "impl")]
    pub implementation: String,
    pub version: String,
    pub schema_digest: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub v: String,
    pub id: u64,
    pub op: String,
    #[serde(default)]
    pub args: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deadline_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RefError {
    pub code: String,
    pub message: String,
    pub retryable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub v: String,
    pub id: u64,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RefError>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub v: String,
    pub event: String,
    #[serde(rename = "ref")]
    pub ref_id: String,
    pub seq: u64,
    pub data: Value,
}

pub fn parse_request_bytes(line: &[u8]) -> Result<Request, RefError> {
    let req: Request = serde_json::from_slice(line).map_err(|e| RefError {
        code: "bad_request".into(),
        message: format!("malformed JSON request: {e}"),
        retryable: false,
        detail: None,
    })?;
    if req.v != CONTRACT {
        return Err(RefError {
            code: "bad_version".into(),
            message: format!("expected contract {CONTRACT}, got {}", req.v),
            retryable: false,
            detail: None,
        });
    }
    Ok(req)
}

pub fn parse_request_line(line: &str) -> Result<Request, RefError> {
    parse_request_bytes(line.as_bytes())
}

pub fn response_ok(id: u64, result: Value) -> Response {
    Response {
        v: CONTRACT.into(),
        id,
        ok: true,
        result: Some(result),
        error: None,
    }
}

pub fn response_error(id: u64, error: RefError) -> Response {
    Response {
        v: CONTRACT.into(),
        id,
        ok: false,
        result: None,
        error: Some(error),
    }
}

pub fn event_line(ref_id: impl Into<String>, seq: u64, event: &str, data: Value) -> Event {
    Event {
        v: CONTRACT.into(),
        event: event.into(),
        ref_id: ref_id.into(),
        seq,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_request_and_rejects_bad_version() {
        let r = parse_request_line(
            r#"{"v":"gd-ref.v1","id":7,"op":"ping","args":{},"deadline_ms":2500}"#,
        )
        .unwrap();
        assert_eq!(r.id, 7);
        assert_eq!(r.op, "ping");
        let err = parse_request_line(r#"{"v":"v0","id":1,"op":"ping"}"#).unwrap_err();
        assert_eq!(err.code, "bad_version");
        let err = parse_request_line("not json").unwrap_err();
        assert_eq!(err.code, "bad_request");
    }
    #[test]
    fn response_serializes_contract_version() {
        let r = response_error(
            3,
            RefError {
                code: "unsupported_op".into(),
                message: "x".into(),
                retryable: false,
                detail: None,
            },
        );
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["v"], "gd-ref.v1");
        assert_eq!(v["ok"], false);
        assert_eq!(v["error"]["code"], "unsupported_op");
    }
}
