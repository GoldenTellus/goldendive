use std::collections::VecDeque;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use gd_mcp::browser::cdp::{CdpTimeouts, CdpTransport};
use gd_mcp::browser::TransportFactory;
use gd_mcp::{
    dispatch, BrowserController, BrowserError, BrowserPolicy, BrowserSource, CoreToolHandler,
    ToolResult, BROWSERS_FILE,
};
use serde_json::{json, Value};

static NEXT: AtomicU64 = AtomicU64::new(1);

struct FakeState {
    sent: Vec<Value>,
    scripts: VecDeque<Value>,
    pending: VecDeque<Value>,
    ws_urls: Vec<String>,
}

struct FakeTransport {
    state: Arc<Mutex<FakeState>>,
}

impl CdpTransport for FakeTransport {
    fn send(&mut self, message: &str) -> Result<(), BrowserError> {
        let value: Value = serde_json::from_str(message).unwrap_or(Value::Null);
        let id = value.get("id").cloned().unwrap_or(json!(0));
        let method = value
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let mut state = self.state.lock().unwrap();
        state.sent.push(value);
        if matches!(method.as_str(), "Page.enable" | "Runtime.enable") {
            state.pending.push_back(json!({"id": id, "result": {}}));
            return Ok(());
        }
        let script = state.scripts.pop_front().unwrap_or_else(|| json!({}));
        let result = if method == "Runtime.evaluate" {
            json!({"result": {"type": "object", "value": script}})
        } else {
            script
        };
        state.pending.push_back(json!({"id": id, "result": result}));
        Ok(())
    }

    fn recv(&mut self, _timeout: Duration) -> Result<String, BrowserError> {
        let mut state = self.state.lock().unwrap();
        match state.pending.pop_front() {
            Some(value) => Ok(value.to_string()),
            None => Err(BrowserError::new("cdp_timeout", "fake timeout")),
        }
    }

    fn close(&mut self) {}
}

fn temp_policy(name: &str) -> (std::path::PathBuf, BrowserPolicy) {
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "gd-mcp-browser-mcp-{}-{id}-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let policy = BrowserPolicy::load(dir.join(BROWSERS_FILE));
    (dir, policy)
}

fn spawn_json_server(body: &str, connections: usize) -> (SocketAddr, thread::JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    )
    .into_bytes();
    let handle = thread::spawn(move || {
        for _ in 0..connections {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let mut buf = [0u8; 4096];
                    let _ = stream.read(&mut buf);
                    let _ = stream.write_all(&response);
                }
                Err(_) => break,
            }
        }
    });
    (addr, handle)
}

fn call(handler: &CoreToolHandler, args: Value) -> ToolResult {
    dispatch(handler, "execute_action", &args)
}

fn error_code(result: &ToolResult) -> String {
    assert!(result.is_error, "expected error, got: {}", result.content);
    result.structured_content.as_ref().unwrap()["error"]["code"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn execute_action_wires_browser_actions_with_grant_lease_and_fallbacks() {
    let (dir, policy) = temp_policy("handler");
    let state = Arc::new(Mutex::new(FakeState {
        sent: Vec::new(),
        scripts: VecDeque::new(),
        pending: VecDeque::new(),
        ws_urls: Vec::new(),
    }));
    let factory_state = state.clone();
    let factory: TransportFactory = Arc::new(move |ws, _timeouts| {
        factory_state.lock().unwrap().ws_urls.push(ws.to_string());
        Ok(Box::new(FakeTransport {
            state: factory_state.clone(),
        }))
    });
    let controller = Arc::new(
        BrowserController::new(policy.clone())
            .with_timeouts(CdpTimeouts::default())
            .with_transport_factory(factory),
    );
    let handler = CoreToolHandler::new().with_browser_controller(controller.clone());

    // Catalog exposes browser.* actions with mutating flags.
    assert!(handler.catalog().guide("browser.list_tabs").is_some());
    let click = handler.catalog().guide("browser.click_text").unwrap();
    assert_eq!(click.app, "browser");
    assert!(click.mutating);
    assert!(
        !handler
            .catalog()
            .guide("browser.list_tabs")
            .unwrap()
            .mutating
    );
    assert!(handler.catalog().guide("browser.navigate").is_some());
    assert!(handler.catalog().guide("browser.type").is_some());

    // MCP without mcpBrowserControl grant -> native fallback with mcp_browser_off.
    let denied = call(
        &handler,
        json!({
            "action_id": "browser.list_tabs",
            "input": {"browser": "chrome", "endpoint": "127.0.0.1:9222"}
        }),
    );
    assert!(!denied.is_error, "{}", denied.content);
    let structured = denied.structured_content.unwrap();
    assert_eq!(structured["route"], "native");
    assert_eq!(structured["fallback"]["code"], "mcp_browser_off");
    assert!(state.lock().unwrap().ws_urls.is_empty());

    // Source spoofing is refused; malformed browser inputs are invalid_args.
    let spoof = call(
        &handler,
        json!({
            "action_id": "browser.list_tabs",
            "input": {"browser": "chrome", "source": "app"}
        }),
    );
    assert_eq!(error_code(&spoof), "invalid_args");
    let missing = call(
        &handler,
        json!({"action_id": "browser.list_tabs", "input": {}}),
    );
    assert_eq!(error_code(&missing), "invalid_args");
    let unknown = call(
        &handler,
        json!({"action_id": "browser.list_tabs", "input": {"browser": "firefox"}}),
    );
    assert_eq!(error_code(&unknown), "invalid_args");

    // App grant unlocks MCP; a closed endpoint falls back to native.
    policy.mcp_grant(BrowserSource::App).unwrap();
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let closed = listener.local_addr().unwrap();
    drop(listener);
    let closed_endpoint = format!("127.0.0.1:{}", closed.port());
    let offline = call(
        &handler,
        json!({
            "action_id": "browser.list_tabs",
            "input": {"browser": "chrome", "endpoint": closed_endpoint}
        }),
    );
    assert!(!offline.is_error);
    assert!(matches!(
        offline.structured_content.unwrap()["fallback"]["code"].as_str(),
        Some("cdp_unavailable" | "cdp_timeout")
    ));

    // CDP discovery + injected transport: click, secure-field refusal, navigate.
    let body = json!([{
        "id": "PAGE1",
        "type": "page",
        "title": "Example",
        "url": "https://example.test/",
        "webSocketDebuggerUrl": "ws://127.0.0.1:9222/devtools/page/PAGE1"
    }])
    .to_string();
    let (addr, handle) = spawn_json_server(&body, 3);
    let endpoint = format!("127.0.0.1:{}", addr.port());

    state
        .lock()
        .unwrap()
        .scripts
        .push_back(json!({"ok": true, "tag": "a"}));
    let clicked = call(
        &handler,
        json!({
            "action_id": "browser.click_text",
            "input": {
                "browser": "chrome",
                "endpoint": endpoint,
                "text": "Sign in",
                "owner": "client-1"
            }
        }),
    );
    assert!(!clicked.is_error, "{}", clicked.content);
    let structured = clicked.structured_content.unwrap();
    assert_eq!(structured["route"], "cdp");
    assert_eq!(structured["result"]["clicked"], true);
    assert_eq!(structured["target_id"], "PAGE1");
    assert_eq!(structured["lease"]["owner"], "client-1");
    assert_eq!(structured["lease"]["ttl_ms"], 30_000);
    assert_eq!(
        controller.leases().holder("PAGE1").as_deref(),
        Some("client-1")
    );
    assert_eq!(
        state.lock().unwrap().ws_urls,
        vec!["ws://127.0.0.1:9222/devtools/page/PAGE1".to_string()]
    );

    state
        .lock()
        .unwrap()
        .scripts
        .push_back(json!({"ok": false, "reason": "secure_field"}));
    let secure = call(
        &handler,
        json!({
            "action_id": "browser.type",
            "input": {
                "browser": "chrome",
                "endpoint": endpoint,
                "text": "secret-value",
                "owner": "client-1"
            }
        }),
    );
    assert_eq!(error_code(&secure), "browser_secure_field");
    assert!(!secure.content.contains("secret-value"));
    assert!(controller.leases().holder("PAGE1").is_none());

    state
        .lock()
        .unwrap()
        .scripts
        .push_back(json!({"frameId": "FRAME1"}));
    let navigated = call(
        &handler,
        json!({
            "action_id": "browser.navigate",
            "input": {
                "browser": "chrome",
                "endpoint": endpoint,
                "url": "https://例子.测试/路径",
                "owner": "client-2"
            }
        }),
    );
    assert!(!navigated.is_error, "{}", navigated.content);
    let structured = navigated.structured_content.unwrap();
    assert_eq!(structured["result"]["navigated"], true);
    assert!(structured["result"]["url"]
        .as_str()
        .unwrap()
        .starts_with("https://xn--"));
    {
        let state = state.lock().unwrap();
        let navigate_call = state
            .sent
            .iter()
            .find(|message| message["method"] == "Page.navigate")
            .expect("Page.navigate sent");
        assert!(navigate_call["params"]["url"]
            .as_str()
            .unwrap()
            .starts_with("https://xn--"));
    }
    handle.join().unwrap();

    // Non-http schemes never reach CDP.
    let bad = call(
        &handler,
        json!({
            "action_id": "browser.navigate",
            "input": {"browser": "chrome", "endpoint": endpoint, "url": "file:///etc/passwd"}
        }),
    );
    assert_eq!(error_code(&bad), "browser_invalid_url");

    // Readonly blocks mutating browser actions but keeps list_tabs read-only.
    let readonly = CoreToolHandler::new()
        .with_readonly(true)
        .with_browser_controller(controller.clone());
    let blocked = call(
        &readonly,
        json!({
            "action_id": "browser.click_text",
            "input": {"browser": "chrome", "text": "Sign in", "endpoint": closed_endpoint}
        }),
    );
    assert_eq!(error_code(&blocked), "blocked_readonly");
    let listed = call(
        &readonly,
        json!({
            "action_id": "browser.list_tabs",
            "input": {"browser": "chrome", "endpoint": closed_endpoint}
        }),
    );
    assert!(!listed.is_error);
    assert!(matches!(
        listed.structured_content.unwrap()["fallback"]["code"].as_str(),
        Some("cdp_unavailable" | "cdp_timeout")
    ));

    // Disabled browser returns native fallback browser_off even with grant.
    policy
        .disable(gd_mcp::BrowserId::Chrome, BrowserSource::App)
        .unwrap();
    let disabled = call(
        &handler,
        json!({
            "action_id": "browser.click_text",
            "input": {"browser": "chrome", "text": "Sign in", "endpoint": "127.0.0.1:9222"}
        }),
    );
    assert!(!disabled.is_error);
    assert_eq!(
        disabled.structured_content.unwrap()["fallback"]["code"],
        "browser_off"
    );
    let _ = fs::remove_dir_all(&dir);
}
