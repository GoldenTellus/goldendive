use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use gd_mcp::browser::actions::{
    validate_click_text, validate_navigate_url, validate_type_text, MAX_CLICK_TEXT_CHARS,
    MAX_TYPE_TEXT_CHARS,
};
use gd_mcp::browser::cdp::{
    CdpClient, CdpSession, CdpTimeouts, CdpTransport, LeaseManager, DEFAULT_LEASE_TTL,
    MAX_CDP_FRAME_BYTES,
};
use gd_mcp::browser::controller::BrowserOutcome;
use gd_mcp::browser::controller::{BrowserController, BrowserRequest, RouteDecision};
use gd_mcp::clock::{Clock, ManualClock};
use gd_mcp::{BrowserError, BrowserId, BrowserPolicy, BrowserSource, BROWSERS_FILE};
use serde_json::{json, Value};

#[derive(Clone)]
enum Frame {
    Response(Value),
    Error(Value),
    Event(Value),
    Timeout,
    Oversized,
}

struct FakeState {
    sent: Vec<Value>,
    scripts: VecDeque<Vec<Frame>>,
    pending: VecDeque<Result<String, BrowserError>>,
    auto_enable: bool,
    ws_urls: Vec<String>,
}

impl FakeState {
    fn new(auto_enable: bool) -> Self {
        Self {
            sent: Vec::new(),
            scripts: VecDeque::new(),
            pending: VecDeque::new(),
            auto_enable,
            ws_urls: Vec::new(),
        }
    }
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
        if state.auto_enable && matches!(method.as_str(), "Page.enable" | "Runtime.enable") {
            state
                .pending
                .push_back(Ok(json!({"id": id, "result": {}}).to_string()));
            return Ok(());
        }
        let frames = state
            .scripts
            .pop_front()
            .unwrap_or_else(|| vec![Frame::Timeout]);
        for frame in frames {
            match frame {
                Frame::Response(result) => state
                    .pending
                    .push_back(Ok(json!({"id": id, "result": result}).to_string())),
                Frame::Error(error) => state
                    .pending
                    .push_back(Ok(json!({"id": id, "error": error}).to_string())),
                Frame::Event(event) => state.pending.push_back(Ok(event.to_string())),
                Frame::Timeout => state
                    .pending
                    .push_back(Err(BrowserError::new("cdp_timeout", "fake timeout"))),
                Frame::Oversized => state
                    .pending
                    .push_back(Ok("x".repeat(MAX_CDP_FRAME_BYTES + 1))),
            }
        }
        Ok(())
    }

    fn recv(&mut self, _timeout: Duration) -> Result<String, BrowserError> {
        let mut state = self.state.lock().unwrap();
        match state.pending.pop_front() {
            Some(result) => result,
            None => Err(BrowserError::new("cdp_timeout", "fake timeout")),
        }
    }

    fn close(&mut self) {}
}

fn client_with(scripts: Vec<Vec<Frame>>, auto_enable: bool) -> (CdpClient, Arc<Mutex<FakeState>>) {
    let mut state = FakeState::new(auto_enable);
    state.scripts = scripts.into();
    let state = Arc::new(Mutex::new(state));
    let client = CdpClient::new(
        Box::new(FakeTransport {
            state: state.clone(),
        }),
        CdpTimeouts::default(),
    );
    (client, state)
}

fn eval_frames(value: Value) -> Vec<Frame> {
    vec![Frame::Response(json!({
        "result": {"type": "object", "value": value}
    }))]
}

#[test]
fn client_frames_calls_skips_events_and_surfaces_errors() {
    let (mut client, state) = client_with(
        vec![
            vec![
                Frame::Event(json!({"method": "Page.frameNavigated", "params": {}})),
                Frame::Response(json!({"value": 42})),
            ],
            vec![Frame::Response(json!({"ok": true}))],
            vec![Frame::Error(json!({"code": -32000, "message": "boom"}))],
            vec![Frame::Timeout],
            vec![Frame::Oversized],
            vec![Frame::Event(json!({"method": "Runtime.consoleAPICalled"})); 70],
        ],
        false,
    );
    let first = client
        .call("Runtime.evaluate", json!({"expression": "x"}))
        .unwrap();
    assert_eq!(first["value"], 42);
    let second = client.call("Page.enable", json!({})).unwrap();
    assert_eq!(second["ok"], true);
    let error = client.call("Runtime.evaluate", json!({})).unwrap_err();
    assert_eq!(error.code, "cdp_protocol_error");
    assert!(error.message.contains("boom"));
    assert_eq!(
        client.call("Page.enable", json!({})).unwrap_err().code,
        "cdp_timeout"
    );
    assert_eq!(
        client.call("Page.enable", json!({})).unwrap_err().code,
        "cdp_response_too_large"
    );
    let flood = client.call("Page.enable", json!({})).unwrap_err();
    assert_eq!(flood.code, "cdp_protocol_error");
    let invalid = client.call("Bad Method", json!({})).unwrap_err();
    assert_eq!(invalid.code, "cdp_protocol_error");

    let sent = &state.lock().unwrap().sent;
    assert_eq!(sent.len(), 6, "invalid method must not be sent");
    assert_eq!(sent[0]["id"], 1);
    assert_eq!(sent[0]["method"], "Runtime.evaluate");
    assert_eq!(sent[0]["params"]["expression"], "x");
    assert_eq!(sent[1]["id"], 2);
    assert_eq!(sent[1]["method"], "Page.enable");
}

#[test]
fn session_enables_domains_and_runs_fixed_actions_with_redaction() {
    // click_text: fixed template, JSON-escaped input, no page secrets returned.
    let (client, state) = client_with(
        vec![vec![Frame::Response(json!({
            "result": {"type": "object", "value": {"ok": true, "tag": "BUTTON", "secret": "ignore"}}
        }))]],
        true,
    );
    let mut session = CdpSession::with_client("PAGE1", client);
    let clicked = session.click_text("He said \"Sign in\"").unwrap();
    assert_eq!(clicked, json!({"clicked": true, "tag": "button"}));
    assert_eq!(session.target_id(), "PAGE1");
    {
        let state = state.lock().unwrap();
        let methods: Vec<&str> = state
            .sent
            .iter()
            .map(|message| message["method"].as_str().unwrap())
            .collect();
        assert_eq!(
            methods,
            vec!["Page.enable", "Runtime.enable", "Runtime.evaluate"]
        );
        let expression = state.sent[2]["params"]["expression"].as_str().unwrap();
        assert!(expression.contains("const TARGET = \"He said \\\"Sign in\\\"\";"));
        assert!(expression.contains("aria-label"));
        assert!(expression.contains("password"));
        assert_eq!(state.sent[2]["params"]["returnByValue"], true);
        assert_eq!(state.sent[2]["params"]["userGesture"], false);
    }
    assert!(state.lock().unwrap().sent[2]["method"] == "Runtime.evaluate");

    // click not found.
    let (client, _) = client_with(
        vec![eval_frames(json!({"ok": false, "reason": "not_found"}))],
        true,
    );
    let mut session = CdpSession::with_client("PAGE1", client);
    assert_eq!(
        session.click_text("missing").unwrap_err().code,
        "browser_element_not_found"
    );

    // type refuses password fields and never returns the typed text.
    let secret_text = "hunter2-secret";
    let (client, state) = client_with(
        vec![eval_frames(json!({"ok": false, "reason": "secure_field"}))],
        true,
    );
    let mut session = CdpSession::with_client("PAGE1", client);
    let error = session.type_text(secret_text).unwrap_err();
    assert_eq!(error.code, "browser_secure_field");
    assert!(!error.message.contains(secret_text));
    let expression = state.lock().unwrap().sent[2]["params"]["expression"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(expression.contains("secure_field"));
    assert!(expression.contains("password"));
    assert!(expression.contains("65536"));

    let (client, _) = client_with(vec![eval_frames(json!({"ok": true, "length": 9}))], true);
    let mut session = CdpSession::with_client("PAGE1", client);
    let typed = session.type_text(secret_text).unwrap();
    assert_eq!(typed, json!({"typed": true, "length": 9}));
    assert!(!typed.to_string().contains(secret_text));

    for reason in ["no_focus", "not_editable", "too_long", "insert_failed"] {
        let (client, _) = client_with(
            vec![eval_frames(json!({"ok": false, "reason": reason}))],
            true,
        );
        let mut session = CdpSession::with_client("PAGE1", client);
        let error = session.type_text("hello").unwrap_err();
        assert!(error.code.starts_with("browser_"), "{reason}: {error:?}");
    }

    // Validation bounds run before any transport call.
    let (client, state) = client_with(vec![], false);
    let mut session = CdpSession::with_client("PAGE1", client);
    assert_eq!(
        session
            .type_text(&"a".repeat(MAX_TYPE_TEXT_CHARS + 1))
            .unwrap_err()
            .code,
        "browser_text_too_long"
    );
    assert_eq!(
        validate_click_text(&"a".repeat(MAX_CLICK_TEXT_CHARS + 1))
            .unwrap_err()
            .code,
        "browser_text_too_long"
    );
    assert_eq!(
        validate_click_text("  \n ").unwrap_err().code,
        "invalid_args"
    );
    assert_eq!(
        validate_type_text("bad\u{0007}").unwrap_err().code,
        "invalid_args"
    );
    assert_eq!(validate_type_text("").unwrap_err().code, "invalid_args");
    assert!(state.lock().unwrap().sent.is_empty());
}

#[test]
fn navigation_is_http_https_only_with_idn_normalization() {
    assert_eq!(
        validate_navigate_url("https://example.test/a?b=1").unwrap(),
        "https://example.test/a?b=1"
    );
    let idn = validate_navigate_url("https://例子.测试/路径").unwrap();
    assert!(idn.starts_with("https://xn--"), "{idn}");
    assert!(idn.ends_with("/%E8%B7%AF%E5%BE%84"), "{idn}");
    for bad in [
        "file:///etc/passwd",
        "chrome://settings",
        "javascript:alert(1)",
        "data:text/html,hi",
        "ftp://example.test/",
        "https://user:pass@example.test/",
        "https://example.test/ path",
        "",
    ] {
        let error = validate_navigate_url(bad).unwrap_err();
        assert_eq!(error.code, "browser_invalid_url", "{bad}");
    }

    let (client, state) = client_with(
        vec![vec![Frame::Response(json!({"frameId": "FRAME1"}))]],
        true,
    );
    let mut session = CdpSession::with_client("PAGE1", client);
    let result = session.navigate("https://例子.测试/路径").unwrap();
    assert_eq!(result["navigated"], true);
    assert_eq!(result["frame_id"], "FRAME1");
    let sent = &state.lock().unwrap().sent;
    assert_eq!(sent[2]["method"], "Page.navigate");
    assert!(sent[2]["params"]["url"]
        .as_str()
        .unwrap()
        .starts_with("https://xn--"));

    let (client, _) = client_with(
        vec![vec![Frame::Response(
            json!({"errorText": "net::ERR_NAME_NOT_RESOLVED"}),
        )]],
        true,
    );
    let mut session = CdpSession::with_client("PAGE1", client);
    let error = session.navigate("https://example.test/").unwrap_err();
    assert_eq!(error.code, "browser_action_failed");
    assert!(error.message.contains("navigation failed"));
    assert!(!error.message.contains("https://example.test/"));

    // Runtime.evaluate exceptionDetails surfaces as browser_action_failed.
    let (mut client, _) = client_with(
        vec![vec![Frame::Response(
            json!({"exceptionDetails": {"text": "ReferenceError"}}),
        )]],
        false,
    );
    let error = client.evaluate("bad()").unwrap_err();
    assert_eq!(error.code, "browser_action_failed");
    assert!(error.message.contains("ReferenceError"));
    // Page.enable + Runtime.enable use the standard methods.
    let (mut client, state) = client_with(
        vec![
            vec![Frame::Response(json!({}))],
            vec![Frame::Response(json!({}))],
        ],
        false,
    );
    client.enable().unwrap();
    let methods: Vec<String> = state
        .lock()
        .unwrap()
        .sent
        .iter()
        .map(|message| message["method"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(methods, vec!["Page.enable", "Runtime.enable"]);
}

#[test]
fn leases_are_single_owner_renewable_releasable_and_expire() {
    let clock = Arc::new(ManualClock::new());
    let manager = LeaseManager::with_clock(Duration::from_secs(30), clock.clone());
    assert_eq!(DEFAULT_LEASE_TTL, Duration::from_secs(30));
    assert_eq!(manager.ttl(), Duration::from_secs(30));

    let first = manager.acquire("PAGE1", "owner-a").unwrap();
    assert_eq!(first.target_id, "PAGE1");
    assert_eq!(first.owner, "owner-a");
    assert_eq!(first.expires_at, clock.now() + Duration::from_secs(30));
    assert_eq!(manager.holder("PAGE1").as_deref(), Some("owner-a"));
    // Same owner re-acquire renews.
    clock.advance(Duration::from_secs(10));
    let renewed = manager.acquire("PAGE1", "owner-a").unwrap();
    assert_eq!(renewed.expires_at, clock.now() + Duration::from_secs(30));
    // Another owner is denied while the lease is active.
    let denied = manager.acquire("PAGE1", "owner-b").unwrap_err();
    assert_eq!(denied.code, "cdp_lease_denied");
    assert_eq!(
        manager.release("PAGE1", "owner-b").unwrap_err().code,
        "cdp_lease_denied"
    );
    assert_eq!(
        manager.renew("PAGE1", "owner-b").unwrap_err().code,
        "cdp_lease_denied"
    );
    // Explicit renew extends the TTL.
    clock.advance(Duration::from_secs(20));
    let extended = manager.renew("PAGE1", "owner-a").unwrap();
    assert_eq!(extended.expires_at, clock.now() + Duration::from_secs(30));
    assert_eq!(manager.active_leases().len(), 1);
    // Release frees the tab for another owner.
    manager.release("PAGE1", "owner-a").unwrap();
    assert!(manager.holder("PAGE1").is_none());
    assert!(manager.release("PAGE1", "owner-a").is_ok());
    let second = manager.acquire("PAGE1", "owner-b").unwrap();
    assert_eq!(second.owner, "owner-b");
    // Expiry reclaims the lease; stale renew/release report structured errors.
    clock.advance(Duration::from_secs(31));
    assert!(manager.holder("PAGE1").is_none());
    assert_eq!(
        manager.renew("PAGE1", "owner-b").unwrap_err().code,
        "cdp_lease_expired"
    );
    let third = manager.acquire("PAGE1", "owner-a").unwrap();
    assert_eq!(third.owner, "owner-a");
    // Invalid owner/target are rejected.
    assert_eq!(
        manager.acquire("", "owner").unwrap_err().code,
        "invalid_args"
    );
    assert_eq!(
        manager.acquire("PAGE1", " ").unwrap_err().code,
        "invalid_args"
    );
}

fn temp_policy(name: &str) -> (std::path::PathBuf, BrowserPolicy) {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "gd-mcp-browser-cdp-{}-{id}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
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

fn target_list_body(ws_port: u16) -> String {
    json!([{
        "id": "PAGE1",
        "type": "page",
        "title": "Example",
        "url": "https://example.test/",
        "webSocketDebuggerUrl": format!("ws://127.0.0.1:{ws_port}/devtools/page/PAGE1")
    }])
    .to_string()
}

#[test]
fn controller_resolves_policy_fallbacks_and_requires_loopback_endpoints() {
    let (dir, policy) = temp_policy("route");
    let controller = BrowserController::new(policy.clone());
    let request = |source, endpoint, app| BrowserRequest {
        browser: BrowserId::Chrome,
        source,
        owner: "owner-1",
        endpoint,
        target: None,
        app,
    };

    // Disabled browser -> native fallback with browser_off.
    policy
        .disable(BrowserId::Chrome, BrowserSource::App)
        .unwrap();
    let outcome = controller
        .list_tabs(&request(
            BrowserSource::CommandBar,
            Some("127.0.0.1:9222"),
            None,
        ))
        .unwrap();
    match outcome {
        BrowserOutcome::FallbackNative { code, .. } => assert_eq!(code, "browser_off"),
        other => panic!("expected fallback, got {other:?}"),
    }
    assert_eq!(
        controller
            .resolve_route(&request(BrowserSource::App, Some("127.0.0.1:9222"), None))
            .unwrap(),
        RouteDecision::FallbackNative {
            code: "browser_off",
            message: "Google Chrome control is disabled".into()
        }
    );
    // High-risk app is a hard refusal even while the browser is disabled.
    let error = controller
        .list_tabs(&request(
            BrowserSource::App,
            Some("127.0.0.1:9222"),
            Some("com.apple.Terminal"),
        ))
        .unwrap_err();
    assert_eq!(error.code, "app_not_allowed");
    policy
        .enable(BrowserId::Chrome, BrowserSource::App)
        .unwrap();

    // MCP without grant -> native fallback mcp_browser_off; command bar/delegate proceed.
    let mcp = controller
        .resolve_route(&request(BrowserSource::Mcp, Some("127.0.0.1:9222"), None))
        .unwrap();
    assert!(matches!(
        mcp,
        RouteDecision::FallbackNative {
            code: "mcp_browser_off",
            ..
        }
    ));
    assert!(matches!(
        controller
            .resolve_route(&request(
                BrowserSource::Delegate,
                Some("127.0.0.1:9222"),
                None
            ))
            .unwrap(),
        RouteDecision::Cdp { .. }
    ));
    assert!(matches!(
        controller
            .resolve_route(&request(BrowserSource::CommandBar, None, None))
            .unwrap(),
        RouteDecision::FallbackNative {
            code: "cdp_unavailable",
            ..
        }
    ));

    // Non-loopback / credentialed endpoints are hard refusals, not fallbacks.
    assert_eq!(
        controller
            .resolve_route(&request(BrowserSource::App, Some("10.0.0.1:9222"), None))
            .unwrap_err()
            .code,
        "cdp_loopback_required"
    );
    assert_eq!(
        controller
            .resolve_route(&request(
                BrowserSource::App,
                Some("http://user@127.0.0.1:9222"),
                None
            ))
            .unwrap_err()
            .code,
        "cdp_credentials_rejected"
    );
    // MCP grant switches the decision to CDP.
    policy.mcp_grant(BrowserSource::App).unwrap();
    assert!(matches!(
        controller
            .resolve_route(&request(BrowserSource::Mcp, Some("127.0.0.1:9222"), None))
            .unwrap(),
        RouteDecision::Cdp { .. }
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn controller_executes_via_cdp_with_lease_and_falls_back_when_unavailable() {
    let (dir, policy) = temp_policy("exec");
    policy.mcp_grant(BrowserSource::App).unwrap();
    let fake_state = Arc::new(Mutex::new(FakeState::new(true)));
    let factory_state = fake_state.clone();
    let factory: gd_mcp::browser::TransportFactory = Arc::new(move |ws, _timeouts| {
        factory_state.lock().unwrap().ws_urls.push(ws.to_string());
        Ok(Box::new(FakeTransport {
            state: factory_state.clone(),
        }))
    });
    let controller = BrowserController::new(policy)
        .with_lease_ttl(Duration::from_secs(30))
        .with_transport_factory(factory);
    let (addr, handle) = spawn_json_server(&target_list_body(9222), 4);
    let endpoint = format!("127.0.0.1:{}", addr.port());
    let request = BrowserRequest {
        browser: BrowserId::Chrome,
        source: BrowserSource::Mcp,
        owner: "mcp-owner",
        endpoint: Some(&endpoint),
        target: None,
        app: None,
    };

    // list_tabs is discovery-only and reports lease holders.
    let listed = controller.list_tabs(&request).unwrap();
    assert!(matches!(
        listed,
        BrowserOutcome::Executed {
            action: "list_tabs",
            ..
        }
    ));
    assert_eq!(listed.to_json()["route"], "cdp");
    assert_eq!(listed.to_json()["result"]["count"], 1);
    assert_eq!(listed.to_json()["result"]["tabs"][0]["id"], "PAGE1");
    assert_eq!(
        listed.to_json()["result"]["tabs"][0]["leased_by"],
        Value::Null
    );

    // click_text leases the tab and executes the fixed evaluate template.
    fake_state
        .lock()
        .unwrap()
        .scripts
        .push_back(eval_frames(json!({"ok": true, "tag": "a"})));
    let clicked = controller.click_text(&request, "Sign in").unwrap();
    let json = clicked.to_json();
    assert_eq!(json["route"], "cdp");
    assert_eq!(json["action"], "click_text");
    assert_eq!(json["result"]["clicked"], true);
    assert_eq!(json["target_id"], "PAGE1");
    assert_eq!(json["lease"]["target_id"], "PAGE1");
    assert_eq!(json["lease"]["owner"], "mcp-owner");
    assert_eq!(
        controller.leases().holder("PAGE1").as_deref(),
        Some("mcp-owner")
    );
    assert_eq!(
        fake_state.lock().unwrap().ws_urls,
        vec!["ws://127.0.0.1:9222/devtools/page/PAGE1".to_string()]
    );

    // Another owner is denied while the lease is held.
    let other = BrowserRequest {
        owner: "other-owner",
        ..request.clone()
    };
    let denied = controller.type_text(&other, "hello").unwrap_err();
    assert_eq!(denied.code, "cdp_lease_denied");
    // Release and re-acquire works for the new owner.
    controller.release_lease("PAGE1", "mcp-owner").unwrap();
    fake_state
        .lock()
        .unwrap()
        .scripts
        .push_back(eval_frames(json!({"ok": true, "length": 5})));
    let typed = controller.type_text(&other, "hello").unwrap();
    assert_eq!(typed.to_json()["result"]["typed"], true);
    assert_eq!(
        controller.leases().holder("PAGE1").as_deref(),
        Some("other-owner")
    );
    assert_eq!(
        controller
            .renew_lease("PAGE1", "other-owner")
            .unwrap()
            .owner,
        "other-owner"
    );

    // Unavailable endpoint falls back to native with cdp_unavailable/cdp_timeout.
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let closed = listener.local_addr().unwrap();
    drop(listener);
    let closed_endpoint = format!("127.0.0.1:{}", closed.port());
    let offline = BrowserRequest {
        endpoint: Some(&closed_endpoint),
        ..request.clone()
    };
    let outcome = controller.list_tabs(&offline).unwrap();
    match outcome {
        BrowserOutcome::FallbackNative { code, .. } => {
            assert!(
                matches!(code, "cdp_unavailable" | "cdp_timeout"),
                "unexpected code {code}"
            )
        }
        other => panic!("expected fallback, got {other:?}"),
    }
    assert_eq!(outcome.to_json()["route"], "native");

    // A discovery server returning an error status also falls back.
    let (bad_addr, bad_handle) = spawn_raw_server(
        b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
    );
    let bad_endpoint = format!("127.0.0.1:{}", bad_addr.port());
    let bad_request = BrowserRequest {
        endpoint: Some(&bad_endpoint),
        ..request.clone()
    };
    let outcome = controller.list_tabs(&bad_request).unwrap();
    match outcome {
        BrowserOutcome::FallbackNative { code, .. } => assert_eq!(code, "cdp_unavailable"),
        other => panic!("expected fallback, got {other:?}"),
    }
    bad_handle.join().unwrap();
    handle.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

fn spawn_raw_server(response: &[u8]) -> (SocketAddr, thread::JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    let response = response.to_vec();
    let handle = thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(&response);
        }
    });
    (addr, handle)
}

#[test]
fn real_ws_transport_refuses_non_loopback_and_credentialed_urls() {
    use gd_mcp::browser::cdp::WsCdpTransport;

    for (url, code) in [
        (
            "ws://10.0.0.5:9222/devtools/page/PAGE1",
            "cdp_loopback_required",
        ),
        (
            "ws://example.com:9222/devtools/page/PAGE1",
            "cdp_loopback_required",
        ),
        (
            "ws://user:pass@127.0.0.1:9222/devtools/page/PAGE1",
            "cdp_credentials_rejected",
        ),
        (
            "wss://127.0.0.1:9222/devtools/page/PAGE1",
            "cdp_invalid_url",
        ),
    ] {
        let error = WsCdpTransport::connect(url, &CdpTimeouts::default()).unwrap_err();
        assert_eq!(error.code, code, "{url}: {error:?}");
        let client_error = CdpClient::connect(url, CdpTimeouts::default()).unwrap_err();
        assert_eq!(client_error.code, code, "{url}: {client_error:?}");
    }
}

#[test]
fn resolve_available_route_probes_discovery_and_falls_back_when_down() {
    let (dir, policy) = temp_policy("probe");
    policy.mcp_grant(BrowserSource::App).unwrap();
    let controller = BrowserController::new(policy);
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let closed = listener.local_addr().unwrap();
    drop(listener);
    let closed_endpoint = format!("127.0.0.1:{}", closed.port());
    let offline = BrowserRequest {
        browser: BrowserId::Chrome,
        source: BrowserSource::Mcp,
        owner: "owner",
        endpoint: Some(&closed_endpoint),
        target: None,
        app: None,
    };
    match controller.resolve_available_route(&offline).unwrap() {
        RouteDecision::FallbackNative { code, .. } => {
            assert!(
                matches!(code, "cdp_unavailable" | "cdp_timeout"),
                "unexpected code {code}"
            )
        }
        other => panic!("expected fallback, got {other:?}"),
    }

    let (addr, handle) = spawn_json_server(&target_list_body(9222), 1);
    let endpoint = format!("127.0.0.1:{}", addr.port());
    let online = BrowserRequest {
        endpoint: Some(&endpoint),
        ..offline
    };
    assert!(matches!(
        controller.resolve_available_route(&online).unwrap(),
        RouteDecision::Cdp { .. }
    ));
    handle.join().unwrap();

    // Empty page target list also falls back with cdp_no_target.
    let (empty, handle) = spawn_json_server("[]", 1);
    let empty_endpoint = format!("127.0.0.1:{}", empty.port());
    let targetless = BrowserRequest {
        endpoint: Some(&empty_endpoint),
        ..online
    };
    match controller.resolve_available_route(&targetless).unwrap() {
        RouteDecision::FallbackNative { code, .. } => assert_eq!(code, "cdp_no_target"),
        other => panic!("expected fallback, got {other:?}"),
    }
    handle.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
