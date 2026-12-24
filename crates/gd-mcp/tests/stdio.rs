use std::io::Cursor;

use gd_mcp::transport::{serve_jsonl, MAX_JSONL_LINE_BYTES};
use gd_mcp::{McpServer, ToolError, ToolHandler, ToolResult};
use serde_json::{json, Value};

struct Fixture;
impl ToolHandler for Fixture {
    fn call(&self, name: &str, _args: &Value) -> Result<ToolResult, ToolError> {
        if name == "status" {
            Ok(ToolResult {
                content: "ok".into(),
                structured_content: Some(json!({"status": "ready"})),
                is_error: false,
            })
        } else {
            Err(ToolError::new("unsupported", "unknown"))
        }
    }
}

fn parse_lines(output: &[u8]) -> Vec<Value> {
    String::from_utf8(output.to_vec())
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn serves_requests_and_ignores_notifications() {
    let h = Fixture;
    let server = McpServer::new(&h);
    let input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n",
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"status","arguments":{}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":4,"method":"nope"}"#,
        "\n",
    );
    let mut out = Vec::new();
    serve_jsonl(&server, Cursor::new(input.as_bytes()), &mut out).unwrap();
    let lines = parse_lines(&out);
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[0]["id"], 1);
    assert_eq!(lines[0]["result"]["serverInfo"]["name"], "goldendive");
    assert_eq!(lines[1]["id"], 2);
    assert_eq!(lines[1]["result"]["tools"].as_array().unwrap().len(), 16);
    assert_eq!(lines[2]["id"], 3);
    assert_eq!(lines[2]["result"]["isError"], false);
    assert_eq!(lines[2]["result"]["structuredContent"]["status"], "ready");
    assert_eq!(lines[3]["id"], 4);
    assert_eq!(lines[3]["error"]["code"], gd_mcp::jsonrpc::METHOD_NOT_FOUND);
    // Notification and blank line produce no output.
}

#[test]
fn rejects_invalid_utf8_and_oversized_lines_without_crashing() {
    let h = Fixture;
    let server = McpServer::new(&h);
    let mut input = Vec::new();
    input.extend_from_slice(&[0xff, 0xfe, b'\n']);
    input.extend(std::iter::repeat_n(b'x', MAX_JSONL_LINE_BYTES + 1));
    input.push(b'\n');
    input.extend_from_slice(br#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#);
    input.push(b'\n');
    let mut out = Vec::new();
    serve_jsonl(&server, Cursor::new(input), &mut out).unwrap();
    let lines = parse_lines(&out);
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["error"]["code"], gd_mcp::jsonrpc::PARSE_ERROR);
    assert_eq!(lines[1]["error"]["code"], gd_mcp::jsonrpc::INVALID_REQUEST);
    assert_eq!(lines[2]["id"], 9);
    assert_eq!(lines[2]["result"], json!({}));
}
