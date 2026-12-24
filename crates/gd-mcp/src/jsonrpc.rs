use serde_json::{json, Value};

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
pub const INTERNAL_ERROR: i64 = -32603;

pub const JSONRPC_VERSION: &str = "2.0";

#[derive(Debug, Clone, PartialEq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }
    pub fn with_data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }
    pub fn to_value(&self) -> Value {
        let mut err = json!({"code": self.code, "message": self.message});
        if let Some(data) = &self.data {
            err["data"] = data.clone();
        }
        err
    }
}

/// Parse one JSON line into a JSON-RPC request object. Returns a parse error for bad JSON
/// and an invalid-request error for JSON that is not a request object.
pub fn parse_request(line: &str) -> Result<(Option<Value>, Value), RpcError> {
    let value: Value = serde_json::from_str(line)
        .map_err(|e| RpcError::new(PARSE_ERROR, format!("parse error: {e}")))?;
    parse_request_value(value)
}

/// Validate an already-parsed JSON value as a JSON-RPC request object.
pub fn parse_request_value(value: Value) -> Result<(Option<Value>, Value), RpcError> {
    let Some(obj) = value.as_object() else {
        return Err(RpcError::new(INVALID_REQUEST, "request must be an object"));
    };
    if obj.get("jsonrpc").and_then(Value::as_str) != Some(JSONRPC_VERSION) {
        return Err(RpcError::new(INVALID_REQUEST, "jsonrpc must be \"2.0\""));
    }
    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        return Err(RpcError::new(INVALID_REQUEST, "missing method"));
    };
    if method.is_empty() {
        return Err(RpcError::new(INVALID_REQUEST, "empty method"));
    }
    if let Some(id) = obj.get("id") {
        if !(id.is_string() || id.is_number() || id.is_null()) {
            return Err(RpcError::new(
                INVALID_REQUEST,
                "id must be string, number or null",
            ));
        }
    }
    let id = obj.get("id").cloned();
    let params = match obj.get("params") {
        None => Value::Null,
        Some(p) if p.is_object() || p.is_array() || p.is_null() => p.clone(),
        Some(_) => {
            return Err(RpcError::new(
                INVALID_REQUEST,
                "params must be object, array or null",
            ))
        }
    };
    let request = json!({"method": method, "params": params});
    Ok((id, request))
}

pub fn success(id: Option<Value>, result: Value) -> Value {
    let mut v = json!({"jsonrpc": JSONRPC_VERSION, "result": result});
    if let Some(id) = id {
        v["id"] = id;
    }
    v
}

pub fn error(id: Option<Value>, err: &RpcError) -> Value {
    let mut v = json!({"jsonrpc": JSONRPC_VERSION, "error": err.to_value()});
    v["id"] = id.unwrap_or(Value::Null);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_requests_and_rejects_bad_shapes() {
        let (id, req) = parse_request(r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#).unwrap();
        assert_eq!(id, Some(json!(7)));
        assert_eq!(req["method"], "ping");
        assert_eq!(req["params"], Value::Null);

        let (id, req) =
            parse_request(r#"{"jsonrpc":"2.0","method":"tools/list","params":{}}"#).unwrap();
        assert_eq!(id, None);
        assert_eq!(req["method"], "tools/list");

        assert_eq!(parse_request("not json").unwrap_err().code, PARSE_ERROR);
        assert_eq!(parse_request("[]").unwrap_err().code, INVALID_REQUEST);
        assert_eq!(
            parse_request(r#"{"jsonrpc":"1.0","id":1,"method":"x"}"#)
                .unwrap_err()
                .code,
            INVALID_REQUEST
        );
        assert_eq!(
            parse_request(r#"{"jsonrpc":"2.0","id":1}"#)
                .unwrap_err()
                .code,
            INVALID_REQUEST
        );
        assert_eq!(
            parse_request(r#"{"jsonrpc":"2.0","id":1,"method":"x","params":"bad"}"#)
                .unwrap_err()
                .code,
            INVALID_REQUEST
        );
    }

    #[test]
    fn serializes_success_and_error() {
        assert_eq!(
            success(Some(json!("a")), json!({"ok": true})),
            json!({"jsonrpc":"2.0","id":"a","result":{"ok":true}})
        );
        assert_eq!(
            success(None, json!({})),
            json!({"jsonrpc":"2.0","result":{}})
        );
        let err = RpcError::new(METHOD_NOT_FOUND, "nope").with_data(json!({"method": "x"}));
        let v = error(Some(json!(1)), &err);
        assert_eq!(v["error"]["code"], METHOD_NOT_FOUND);
        assert_eq!(v["error"]["data"], json!({"method": "x"}));
        assert_eq!(error(None, &err)["id"], Value::Null);
    }
}
