use gd_mcp::{McpServer, ToolError, ToolHandler, ToolResult, TOOL_NAMES};
use serde_json::{json, Value};

struct Fixture;
impl ToolHandler for Fixture {
    fn call(&self, name: &str, args: &Value) -> Result<ToolResult, ToolError> {
        match name {
            "status" => Ok(ToolResult {
                content: "ready".into(),
                structured_content: Some(
                    json!({"mode": args.get("mode").cloned().unwrap_or(Value::Null)}),
                ),
                is_error: false,
            }),
            "act" => Err(ToolError::new("blocked_readonly", "readonly mode")),
            _ => Ok(ToolResult {
                content: format!("ran {name}"),
                structured_content: None,
                is_error: false,
            }),
        }
    }
}

fn call(server: &McpServer<'_>, line: &str) -> Value {
    let out = server.handle_line(line).expect("response");
    serde_json::from_str(&out).unwrap()
}

#[test]
fn initialize_ping_and_notification() {
    let h = Fixture;
    let server = McpServer::new(&h);
    let init = call(
        &server,
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#,
    );
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(init["result"]["serverInfo"]["name"], "goldendive");
    assert_eq!(
        init["result"]["capabilities"]["tools"]["listChanged"],
        false
    );

    assert!(server
        .handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
        .is_none());
    let ping = call(&server, r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#);
    assert_eq!(ping["result"], json!({}));
}

#[test]
fn tools_list_exposes_all_16_tools() {
    let h = Fixture;
    let server = McpServer::new(&h);
    let resp = call(
        &server,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/list","params":{}}"#,
    );
    let tools = resp["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), TOOL_NAMES.len());
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    for name in TOOL_NAMES {
        assert!(names.contains(&name), "missing {name}");
    }
    let act = tools.iter().find(|t| t["name"] == "act").unwrap();
    assert_eq!(act["annotations"]["readOnlyHint"], false);
    assert_eq!(act["inputSchema"]["type"], "object");
}

#[test]
fn tools_call_maps_results_and_errors() {
    let h = Fixture;
    let server = McpServer::new(&h);
    let ok = call(
        &server,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"status","arguments":{"mode":"dry-run"}}}"#,
    );
    assert_eq!(ok["result"]["content"][0]["text"], "ready");
    assert_eq!(
        ok["result"]["structuredContent"],
        json!({"mode": "dry-run"})
    );
    assert_eq!(ok["result"]["isError"], false);

    let err = call(
        &server,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"act","arguments":{}}}"#,
    );
    assert_eq!(err["result"]["isError"], true);
    assert!(err["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("blocked_readonly"));

    let unknown = call(
        &server,
        r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"bogus","arguments":{}}}"#,
    );
    assert_eq!(unknown["result"]["isError"], true);

    let missing = call(
        &server,
        r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{}}"#,
    );
    assert_eq!(missing["error"]["code"], gd_mcp::jsonrpc::INVALID_PARAMS);

    let bad_args = call(
        &server,
        r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"status","arguments":[]}}"#,
    );
    assert_eq!(bad_args["error"]["code"], gd_mcp::jsonrpc::INVALID_PARAMS);
}

#[test]
fn protocol_errors_and_value_entrypoint() {
    let h = Fixture;
    let server = McpServer::new(&h);
    let parse = call(&server, "{");
    assert_eq!(parse["error"]["code"], gd_mcp::jsonrpc::PARSE_ERROR);
    assert_eq!(parse["id"], Value::Null);

    let unknown = call(&server, r#"{"jsonrpc":"2.0","id":9,"method":"nope"}"#);
    assert_eq!(unknown["error"]["code"], gd_mcp::jsonrpc::METHOD_NOT_FOUND);

    let invalid = call(&server, r#"{"jsonrpc":"1.0","id":10,"method":"ping"}"#);
    assert_eq!(invalid["error"]["code"], gd_mcp::jsonrpc::INVALID_REQUEST);

    let via_value = server
        .handle_value(json!({"jsonrpc":"2.0","id":11,"method":"ping"}))
        .unwrap();
    assert_eq!(via_value["id"], 11);
}
