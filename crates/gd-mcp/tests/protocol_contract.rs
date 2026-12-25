use gd_mcp::control_plane::ControlPlane;
use gd_mcp::health::HealthInfo;
use gd_mcp::http::{handle_http_request, MCP_PATH};
use gd_mcp::jsonrpc::{INVALID_REQUEST, JSONRPC_VERSION, METHOD_NOT_FOUND, PARSE_ERROR};
use gd_mcp::sse::{SseEvent, KEEP_ALIVE_FRAME};
use gd_mcp::{handle_control_request, McpServer, ToolError, ToolHandler, ToolResult, TOOL_NAMES};
use gd_protocol::schema;
use serde_json::{json, Value};

const CONTRACT: &str = include_str!("../../../protocol/contracts/mcp_contract.json");

fn contract() -> Value {
    serde_json::from_str(CONTRACT).expect("mcp contract fixture")
}

struct FixtureHandler;

impl ToolHandler for FixtureHandler {
    fn call(&self, name: &str, args: &Value) -> Result<ToolResult, ToolError> {
        Ok(ToolResult {
            content: name.into(),
            structured_content: Some(json!({"ok": true, "args": args})),
            is_error: false,
        })
    }
}

fn headers(case: &Value) -> Vec<(String, String)> {
    let content_type = case
        .get("content_type")
        .and_then(Value::as_str)
        .unwrap_or("application/json");
    let mut out = vec![("Content-Type".into(), content_type.into())];
    if let Some(accept) = case.get("accept").and_then(Value::as_str) {
        out.push(("Accept".into(), accept.into()));
    }
    out
}

#[test]
fn server_initialize_ping_tools_and_metadata_match_fixture() {
    let fixture = contract();
    let server_info = &fixture["server"];
    assert_eq!(server_info["name"], gd_mcp::server::SERVER_NAME);
    assert_eq!(
        server_info["default_protocol_version"],
        gd_mcp::server::DEFAULT_PROTOCOL_VERSION
    );
    assert_eq!(server_info["mcp_path"], MCP_PATH);
    assert_eq!(server_info["health_path"], gd_mcp::endpoint::HEALTH_PATH);
    assert_eq!(server_info["status_path"], gd_mcp::endpoint::STATUS_PATH);

    let handler = FixtureHandler;
    let server = McpServer::new(&handler);

    let init = server
        .handle_value(fixture["initialize"]["request"].clone())
        .expect("initialize response");
    assert_eq!(init["jsonrpc"], JSONRPC_VERSION);
    assert_eq!(init["id"], 1);
    let expected = &fixture["initialize"]["expected_result"];
    assert_eq!(
        init["result"]["protocolVersion"],
        expected["protocolVersion"]
    );
    assert_eq!(init["result"]["capabilities"], expected["capabilities"]);
    assert_eq!(
        init["result"]["serverInfo"]["name"],
        expected["serverInfo"]["name"]
    );
    assert_eq!(
        init["result"]["serverInfo"]["version"],
        gd_mcp::server::SERVER_VERSION
    );
    assert_eq!(init["result"]["instructions"], expected["instructions"]);

    let ping = server
        .handle_value(fixture["ping"]["request"].clone())
        .expect("ping response");
    assert_eq!(ping, fixture["ping"]["expected_response"]);

    let notification = server.handle_line(fixture["notification"]["line"].as_str().unwrap());
    assert!(notification.is_none(), "notifications produce no response");

    let list = server
        .handle_value(fixture["tools_list"]["request"].clone())
        .expect("tools/list response");
    let tools = list["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    let expected_names: Vec<&str> = fixture["tools_list"]["names"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap())
        .collect();
    assert_eq!(names, expected_names);
    assert_eq!(names.as_slice(), TOOL_NAMES.as_slice());
    for tool in tools {
        assert_eq!(tool["inputSchema"]["type"], "object");
        assert!(tool["inputSchema"]["properties"].is_object());
        assert!(tool["annotations"]["readOnlyHint"].is_boolean());
    }
}

#[test]
fn error_envelopes_match_fixture() {
    let fixture = contract();
    let handler = FixtureHandler;
    let server = McpServer::new(&handler);
    let mut codes = std::collections::BTreeSet::new();
    for case in fixture["errors"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let line = case["line"].as_str().unwrap();
        let response = server
            .handle_line(line)
            .unwrap_or_else(|| panic!("{name}: expected error response"));
        let value: Value = serde_json::from_str(&response).unwrap();
        assert_eq!(value["jsonrpc"], JSONRPC_VERSION, "{name}");
        assert_eq!(value["error"]["code"], case["code"], "{name}");
        if let Some(message) = case.get("message").and_then(Value::as_str) {
            assert_eq!(value["error"]["message"], message, "{name}");
        }
        if let Some(prefix) = case.get("message_prefix").and_then(Value::as_str) {
            assert!(
                value["error"]["message"]
                    .as_str()
                    .unwrap()
                    .starts_with(prefix),
                "{name}"
            );
        }
        codes.insert(case["code"].as_i64().unwrap());
    }
    for code in [PARSE_ERROR, INVALID_REQUEST, METHOD_NOT_FOUND] {
        assert!(
            codes.contains(&code),
            "fixture missing JSON-RPC code {code}"
        );
    }
}

#[test]
fn http_status_cases_and_health_match_fixture() {
    let fixture = contract();
    let handler = FixtureHandler;
    let server = McpServer::new(&handler);
    for case in fixture["http"]["status_cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let method = case["method"].as_str().unwrap();
        let path = case["path"].as_str().unwrap();
        let body = case.get("body").and_then(Value::as_str).unwrap_or("");
        let response = handle_http_request(&server, method, path, &headers(case), body.as_bytes());
        assert_eq!(response.status, case["status"], "{name}");
        if name == "method_not_allowed" {
            assert_eq!(response.header("Allow"), Some("POST"));
        }
        if name == "notification" {
            assert!(response.body.is_empty());
        }
        if name == "parse_error" {
            let value: Value = serde_json::from_slice(&response.body).unwrap();
            assert_eq!(value["error"]["code"], PARSE_ERROR);
            assert_eq!(value["id"], Value::Null);
        }
        if name == "ok" {
            let value: Value = serde_json::from_slice(&response.body).unwrap();
            assert_eq!(value["result"], json!({}));
        }
    }

    let health = HealthInfo::default().to_json(0, 0);
    for field in fixture["http"]["health_fields"].as_array().unwrap() {
        let field = field.as_str().unwrap();
        assert!(
            health.get(field).is_some(),
            "health payload missing fixture field {field}"
        );
    }
    assert_eq!(health["status"], "ok");
    assert_eq!(health["server"], fixture["server"]["name"]);
    assert_eq!(
        health["protocolVersion"],
        fixture["server"]["default_protocol_version"]
    );
}

#[test]
fn sse_and_jsonrpc_envelopes_match_fixture() {
    let fixture = contract();
    let sse = &fixture["sse"];
    let id = sse["id"].as_u64().unwrap();
    let data = sse["data"].as_str().unwrap();
    let event = SseEvent::message(Some(id), data);
    assert_eq!(event.event, sse["event"]);
    assert_eq!(event.encode().unwrap(), sse["frame"].as_str().unwrap());
    assert_eq!(KEEP_ALIVE_FRAME, sse["keep_alive"].as_str().unwrap());
    let _: Value = serde_json::from_str(data).expect("SSE data is JSON-RPC JSON");

    let ping = &fixture["ping"];
    let (request_id, _) =
        gd_mcp::jsonrpc::parse_request(&ping["request"].to_string()).expect("ping request parses");
    assert_eq!(request_id, Some(json!(2)));
    let success = gd_mcp::jsonrpc::success(Some(json!(2)), json!({}));
    assert_eq!(success, ping["expected_response"]);
}

#[test]
fn control_plane_error_and_shared_protocol_identifiers_match_fixture() {
    let fixture = contract();
    let case = &fixture["control_plane"]["task_error_case"];
    let path = case["path"].as_str().unwrap();
    assert_eq!(path, gd_mcp::AGENT_TASK_PATH);
    let request_headers: Vec<(String, String)> = case["headers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pair| {
            (
                pair[0].as_str().unwrap().to_string(),
                pair[1].as_str().unwrap().to_string(),
            )
        })
        .collect();
    let response = handle_control_request(
        &ControlPlane::default(),
        case["method"].as_str().unwrap(),
        path,
        &request_headers,
        case["body"].as_str().unwrap().as_bytes(),
    );
    assert_eq!(response.status, case["status"].as_u64().unwrap() as u16);
    let body: Value = serde_json::from_slice(&response.body).unwrap();
    assert_eq!(body["error"]["code"], case["error_code"]);
    assert_eq!(body["error"]["message"], case["error_message"]);

    let schema_value: Value = serde_json::from_str(schema::SCHEMA_JSON).unwrap();
    let shared = &fixture["shared_protocol"];
    assert_eq!(shared["protocol_id"], gd_protocol::PROTOCOL_ID);
    let modes: Vec<&str> = schema_value["x-modes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    let fixture_modes: Vec<&str> = shared["modes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(modes, fixture_modes);
    let client_errors: Vec<&str> = schema_value["x-client-errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    let fixture_errors: Vec<&str> = shared["client_errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(client_errors, fixture_errors);

    // MCP tool schemas expose the same four protocol modes.
    let tools = gd_mcp::tools::tools();
    for tool_name in ["run_task", "set_mode"] {
        let tool = tools.iter().find(|tool| tool.name == tool_name).unwrap();
        let enum_values: Vec<&str> = tool.input_schema["properties"]["mode"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(enum_values, fixture_modes, "{tool_name}");
    }

    // All fixture protocol pass-through errors are protocol client errors.
    for error in shared["protocol_errors_passthrough_to_mcp"]
        .as_array()
        .unwrap()
    {
        assert!(client_errors.contains(&error.as_str().unwrap()));
    }
}
