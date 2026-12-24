use gd_mcp::http::{
    handle_http_request, header_value, HttpResponse, MAX_HTTP_BODY_BYTES, MAX_HTTP_HEADERS,
    MCP_PATH,
};
use gd_mcp::jsonrpc::{INVALID_REQUEST, METHOD_NOT_FOUND, PARSE_ERROR};
use gd_mcp::{McpServer, ToolError, ToolHandler, ToolResult};
use serde_json::{json, Value};
const NOTIFY: &str = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
struct Fixture;
impl ToolHandler for Fixture {
    fn call(&self, name: &str, args: &Value) -> Result<ToolResult, ToolError> {
        if name == "act" {
            return Err(ToolError::new("blocked_readonly", "readonly mode"));
        }
        Ok(ToolResult {
            content: name.into(),
            structured_content: Some(json!({"echo": args})),
            is_error: false,
        })
    }
}
fn hdrs() -> Vec<(String, String)> {
    vec![
        ("Content-Type".into(), "application/json".into()),
        ("Accept".into(), "application/json, */*".into()),
    ]
}
fn req(
    server: &McpServer<'_>,
    method: &str,
    path: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> HttpResponse {
    handle_http_request(server, method, path, headers, body)
}
fn post(server: &McpServer<'_>, body: &str) -> HttpResponse {
    req(server, "POST", MCP_PATH, &hdrs(), body.as_bytes())
}
fn body(resp: &HttpResponse) -> Value {
    serde_json::from_slice(&resp.body).unwrap()
}
#[test]
fn post_matches_stdio_for_mcp_methods() {
    let h = Fixture;
    let server = McpServer::new(&h);
    let reqs = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"status","arguments":{"mode":"dry-run"}}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"act","arguments":{}}}"#,
    ];
    for r in reqs {
        let resp = post(&server, r);
        assert_eq!(resp.status, 200);
        assert_eq!(resp.header("Content-Type"), Some("application/json"));
        assert_eq!(resp.header("content-type"), Some("application/json"));
        let http_body = String::from_utf8(resp.body).unwrap();
        assert_eq!(http_body, server.handle_line(r).unwrap());
    }
    let init = body(&post(&server, reqs[0]));
    assert_eq!(init["result"]["serverInfo"]["name"], "goldendive");
    let list = body(&post(&server, reqs[1]));
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 16);
    let call = body(&post(&server, reqs[2]));
    let echo = &call["result"]["structuredContent"]["echo"];
    assert_eq!(echo["mode"], "dry-run");
    let err = body(&post(&server, reqs[3]));
    assert_eq!(err["result"]["isError"], true);
    assert_eq!(err["id"], 4);
}
#[test]
fn status_mapping_for_notifications_and_rejections() {
    let h = Fixture;
    let server = McpServer::new(&h);
    let ping = br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    let note = post(&server, NOTIFY);
    assert_eq!((note.status, note.body.len()), (202, 0));
    assert_eq!(note.header("content-length"), Some("0"));
    assert_eq!(note.header("content-type"), None);
    let ok_ct = (
        "Content-Type".to_string(),
        "APPLICATION/JSON; charset=utf-8".to_string(),
    );
    let bad_ct = ("Content-Type".to_string(), "text/plain".to_string());
    let ok_accept = ("Accept".to_string(), "*/*".to_string());
    let bad_accept = ("Accept".to_string(), "text/plain".to_string());
    let send = |headers: &[(String, String)]| req(&server, "POST", MCP_PATH, headers, ping);
    assert_eq!(send(&[bad_ct, ok_accept.clone()]).status, 415);
    assert_eq!(send(std::slice::from_ref(&ok_accept)).status, 415);
    assert_eq!(send(&[ok_ct.clone(), bad_accept]).status, 406);
    assert_eq!(send(std::slice::from_ref(&ok_ct)).status, 406);
    for accept in [
        "application/json",
        "text/event-stream",
        "*/*",
        "text/plain, application/json; q=0.5",
    ] {
        let hs = [ok_ct.clone(), ("Accept".to_string(), accept.to_string())];
        assert_eq!(send(&hs).status, 200, "{accept}");
    }
    let big = vec![b' '; MAX_HTTP_BODY_BYTES + 1];
    let resp = req(&server, "POST", MCP_PATH, &hdrs(), &big);
    assert_eq!((resp.status, resp.body.len()), (413, 0));
    let max = vec![b' '; MAX_HTTP_BODY_BYTES];
    let resp = req(&server, "POST", MCP_PATH, &hdrs(), &max);
    assert_eq!(resp.status, 400);
    assert_eq!(body(&resp)["error"]["code"], PARSE_ERROR);
    let cases: [&[u8]; 3] = [&[0xff, 0xfe], b"{", b""];
    for raw in cases {
        let resp = req(&server, "POST", MCP_PATH, &hdrs(), raw);
        assert_eq!(resp.status, 400);
        assert_eq!(resp.header("content-type"), Some("application/json"));
        assert_eq!(body(&resp)["error"]["code"], PARSE_ERROR);
        assert_eq!(body(&resp)["id"], Value::Null);
    }
    let invalid = post(&server, "[]");
    assert_eq!(invalid.status, 400);
    assert_eq!(body(&invalid)["error"]["code"], INVALID_REQUEST);
    let unknown = post(&server, r#"{"jsonrpc":"2.0","id":1,"method":"nope"}"#);
    assert_eq!(unknown.status, 200);
    assert_eq!(body(&unknown)["error"]["code"], METHOD_NOT_FOUND);
}
#[test]
fn unsupported_methods_paths_and_header_bounds() {
    let h = Fixture;
    let server = McpServer::new(&h);
    let hs = hdrs();
    for m in ["GET", "DELETE", "PUT", "OPTIONS", "post"] {
        let resp = req(&server, m, MCP_PATH, &hs, b"");
        assert_eq!(resp.status, 405, "{m}");
        assert_eq!(resp.header("Allow"), Some("POST"));
        assert_eq!(resp.header("allow"), Some("POST"));
        assert!(resp.body.is_empty());
    }
    for p in ["/", "/other", "/mcp/", "/mcp?x=1"] {
        for m in ["GET", "POST"] {
            assert_eq!(req(&server, m, p, &hs, b"{}").status, 404, "{m} {p}");
        }
    }
    let ping = br#"{"jsonrpc":"2.0","id":5,"method":"ping"}"#;
    let many: Vec<(String, String)> = (0..=MAX_HTTP_HEADERS)
        .map(|i| (format!("X-{i}"), "v".into()))
        .collect();
    assert_eq!(req(&server, "POST", MCP_PATH, &many, ping).status, 431);
    let huge = [("X-Big".to_string(), "a".repeat(70 * 1024))];
    assert_eq!(req(&server, "POST", MCP_PATH, &huge, ping).status, 431);
}
#[test]
fn headers_case_insensitive_serialization_and_no_session_leakage() {
    let h = Fixture;
    let server = McpServer::new(&h);
    let hs = vec![
        (
            "content-type".to_string(),
            "application/json; charset=utf-8".to_string(),
        ),
        ("ACCEPT".to_string(), "text/event-stream".to_string()),
    ];
    assert_eq!(
        header_value(&hs, "Content-Type"),
        Some("application/json; charset=utf-8")
    );
    assert_eq!(header_value(&hs, "Missing"), None);
    let ping = br#"{"jsonrpc":"2.0","id":5,"method":"ping"}"#;
    let resp = req(&server, "POST", MCP_PATH, &hs, ping);
    assert_eq!(resp.status, 200);
    assert_eq!(body(&resp)["id"], 5);
    let mut hs = hdrs();
    hs.push(("Authorization".into(), "Bearer top-secret".into()));
    hs.push(("Cookie".into(), "session=secret-cookie".into()));
    hs.push(("Mcp-Session-Id".into(), "client-session".into()));
    let ping = br#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#;
    let resp = req(&server, "POST", MCP_PATH, &hs, ping);
    assert_eq!(resp.status, 200);
    for name in ["authorization", "cookie", "mcp-session-id"] {
        assert_eq!(resp.header(name), None, "{name}");
    }
    let text = String::from_utf8(resp.to_bytes()).unwrap();
    let (head, tail) = text.split_once("\r\n\r\n").unwrap();
    assert!(head.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(head.contains("Content-Type: application/json\r\n"));
    assert!(head.ends_with(&format!("Content-Length: {}", resp.body.len())));
    assert_eq!(tail, String::from_utf8(resp.body.clone()).unwrap());
    assert!(!text.contains("top-secret") && !text.contains("secret-cookie"));
    assert_eq!(body(&resp)["id"], 9);
    let accepted = post(&server, NOTIFY);
    assert_eq!(
        String::from_utf8(accepted.to_bytes()).unwrap(),
        "HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\n\r\n"
    );
}
