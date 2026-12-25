use serde_json::{json, Value};

use crate::jsonrpc::{
    error, parse_request, parse_request_value, success, RpcError, INVALID_PARAMS, METHOD_NOT_FOUND,
};
use crate::registry::{dispatch_with_identity, CallIdentity, ToolHandler, ToolResult};
use crate::tools;

pub const DEFAULT_PROTOCOL_VERSION: &str = "2025-03-26";
pub const SERVER_NAME: &str = "goldendive";
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Synchronous JSON-RPC 2.0 MCP dispatcher shared by HTTP and stdio transports.
#[derive(Clone, Copy)]
pub struct McpServer<'a> {
    handler: &'a dyn ToolHandler,
    protocol_version: &'static str,
}

impl<'a> McpServer<'a> {
    pub fn new(handler: &'a dyn ToolHandler) -> Self {
        Self {
            handler,
            protocol_version: DEFAULT_PROTOCOL_VERSION,
        }
    }

    pub fn with_protocol_version(mut self, version: &'static str) -> Self {
        self.protocol_version = version;
        self
    }

    /// Handle one JSON-RPC line. Notifications return None (no response).
    pub fn handle_line(&self, line: &str) -> Option<String> {
        self.handle_line_with_identity(line, &CallIdentity::default())
    }

    /// Handle one JSON-RPC line with a per-request caller identity (client token).
    pub fn handle_line_with_identity(&self, line: &str, identity: &CallIdentity) -> Option<String> {
        let response = match parse_request(line) {
            Ok((id, request)) => self.dispatch_request(id, &request, identity),
            Err(e) => Some(error(None, &e)),
        };
        response.map(|v| v.to_string())
    }

    /// Handle an already-parsed JSON-RPC request value.
    pub fn handle_value(&self, value: Value) -> Option<Value> {
        self.handle_value_with_identity(value, &CallIdentity::default())
    }

    /// Handle an already-parsed JSON-RPC request value with caller identity.
    pub fn handle_value_with_identity(
        &self,
        value: Value,
        identity: &CallIdentity,
    ) -> Option<Value> {
        match parse_request_value(value) {
            Ok((id, request)) => self.dispatch_request(id, &request, identity),
            Err(e) => Some(error(None, &e)),
        }
    }

    fn dispatch_request(
        &self,
        id: Option<Value>,
        request: &Value,
        identity: &CallIdentity,
    ) -> Option<Value> {
        let method = request["method"].as_str().unwrap_or_default();
        let params = &request["params"];
        if method.starts_with("notifications/") {
            return None;
        }
        // Requests without an id are notifications unless they need a response.
        id.as_ref()?;
        match method {
            "initialize" => Some(success(id, self.initialize(params))),
            "ping" => Some(success(id, json!({}))),
            "tools/list" => Some(success(id, self.tools_list())),
            "tools/call" => match self.tools_call(params, identity) {
                Ok(result) => Some(success(id, tool_result_json(&result))),
                Err(e) => Some(error(id, &e)),
            },
            other => Some(error(
                id,
                &RpcError::new(METHOD_NOT_FOUND, format!("unknown method: {other}")),
            )),
        }
    }

    fn initialize(&self, params: &Value) -> Value {
        let requested = params
            .get("protocolVersion")
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .unwrap_or(self.protocol_version);
        json!({
            "protocolVersion": requested,
            "capabilities": {"tools": {"listChanged": false}},
            "serverInfo": {"name": SERVER_NAME, "version": SERVER_VERSION},
            "instructions": "goldendive desktop agent tools. Act on the local Mac; respect safety modes."
        })
    }

    fn tools_list(&self) -> Value {
        let list: Vec<Value> = tools::tools()
            .into_iter()
            .map(|t| {
                json!({
                    "name": t.name,
                    "description": t.description,
                    "inputSchema": t.input_schema,
                    "annotations": {"readOnlyHint": t.read_only}
                })
            })
            .collect();
        json!({"tools": list})
    }

    fn tools_call(&self, params: &Value, identity: &CallIdentity) -> Result<ToolResult, RpcError> {
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return Err(RpcError::new(
                INVALID_PARAMS,
                "tools/call requires string name",
            ));
        };
        let args = match params.get("arguments") {
            None | Some(Value::Null) => &json!({}),
            Some(v) if v.is_object() => v,
            Some(_) => {
                return Err(RpcError::new(
                    INVALID_PARAMS,
                    "tools/call arguments must be an object",
                ))
            }
        };
        Ok(dispatch_with_identity(self.handler, name, args, identity))
    }
}

pub fn tool_result_json(result: &ToolResult) -> Value {
    let mut content = vec![json!({"type": "text", "text": result.content})];
    if let Some(structured) = &result.structured_content {
        content.push(json!({
            "type": "text",
            "text": serde_json::to_string(structured).unwrap_or_default()
        }));
    }
    let mut out = json!({"content": content, "isError": result.is_error});
    if let Some(structured) = &result.structured_content {
        out["structuredContent"] = structured.clone();
    }
    out
}
