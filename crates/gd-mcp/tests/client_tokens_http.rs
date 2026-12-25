#[path = "support/mod.rs"]
mod support;

use std::collections::HashMap;
use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use gd_discovery::ActionSpec;
use gd_mcp::runtime::{ActRequest, ObserveRequest, RuntimeBackend};
use gd_mcp::{
    dispatch_with_identity, CallIdentity, CoreToolHandler, HttpPolicy, McpHttpServer, McpServer,
    TokenStore, ToolError, ToolHandler, TOKEN_SCOPE_DENIED,
};
use serde_json::{json, Value};
use support::Client;

static NEXT: AtomicU64 = AtomicU64::new(1);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Self {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "gd-mcp-token-http-{}-{}-{name}",
            std::process::id(),
            id
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("temp dir");
        Self { path }
    }

    fn path(&self) -> &std::path::Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn apps(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

#[derive(Default)]
struct Recording {
    calls: Mutex<Vec<(String, Value)>>,
}

impl Recording {
    fn record(&self, name: &str, value: Value) {
        self.calls.lock().unwrap().push((name.into(), value));
    }

    fn calls(&self) -> Vec<(String, Value)> {
        self.calls.lock().unwrap().clone()
    }

    fn count(&self, name: &str) -> usize {
        self.calls().iter().filter(|(tool, _)| tool == name).count()
    }
}

impl RuntimeBackend for Recording {
    fn status(&self) -> Result<Value, ToolError> {
        self.record("status", json!({}));
        Ok(json!({"summary": "ready"}))
    }
    fn observe(&self, request: ObserveRequest) -> Result<Value, ToolError> {
        self.record("observe", json!({"app": request.app}));
        Ok(json!({"summary": "observed", "app": request.app}))
    }
    fn act(&self, request: ActRequest) -> Result<Value, ToolError> {
        let ops: Vec<String> = request
            .plan
            .steps
            .iter()
            .map(|step| step.op.clone())
            .collect();
        self.record("act", json!({"app": request.app, "ops": ops}));
        Ok(json!({"summary": "acted", "app": request.app}))
    }
    fn execute_action(&self, action: &ActionSpec, input: &Value) -> Result<Value, ToolError> {
        self.record(
            "execute_action",
            json!({"id": action.id, "app": action.app, "input": input}),
        );
        Ok(json!({"summary": "action done"}))
    }
}

struct Running {
    addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Running {
    fn start(policy: HttpPolicy, handler: Arc<dyn ToolHandler>) -> Self {
        let http = McpHttpServer::bind_loopback(0)
            .unwrap()
            .with_timeout(Duration::from_secs(2))
            .with_policy(policy)
            .with_control_plane(
                gd_mcp::ControlPlane::default().with_providers(vec![json!({"name": "p"})]),
            );
        let addr = http.local_addr();
        let shutdown = Arc::new(AtomicBool::new(false));
        let stop = shutdown.clone();
        let handle = thread::spawn(move || {
            http.run_until(&McpServer::new(handler.as_ref()), stop)
                .unwrap();
        });
        Self {
            addr,
            shutdown,
            handle: Some(handle),
        }
    }

    fn stop(mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            handle.join().unwrap();
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn request(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> (u16, HashMap<String, String>, String, Value) {
    let mut client = Client::new(addr);
    let mut raw = format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
    for (name, value) in headers {
        raw.push_str(&format!("{name}: {value}\r\n"));
    }
    if let Some(body) = body {
        raw.push_str(&format!(
            "Content-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ));
    } else {
        raw.push_str("\r\n");
    }
    client.send_str(&raw);
    let (head, body) = client.read_response().expect("response");
    let headers: HashMap<String, String> = head
        .headers
        .iter()
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    let text = String::from_utf8_lossy(&body).into_owned();
    let parsed = serde_json::from_str(&text).unwrap_or(Value::Null);
    (head.status, headers, text, parsed)
}

fn rpc_call(
    addr: SocketAddr,
    path: &str,
    token: Option<&str>,
    extra: &[(&str, &str)],
    name: &str,
    arguments: Value,
) -> (u16, Value, String) {
    let mut headers: Vec<(&str, &str)> = Vec::new();
    let auth;
    if let Some(token) = token {
        auth = token.to_string();
        headers.push(("Authorization", &auth));
    }
    headers.extend_from_slice(extra);
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {"name": name, "arguments": arguments},
    })
    .to_string();
    let (status, _, text, parsed) = request(addr, "POST", path, &headers, Some(&body));
    (status, parsed, text)
}

fn bearer(secret: &str) -> String {
    format!("Bearer {secret}")
}

#[test]
fn client_token_mcp_scope_owner_and_non_mcp_403() {
    let dir = TempDir::new("matrix");
    let store = TokenStore::new(dir.path().join("tokens.json"));
    let created = store
        .create("excel-bot", &apps(&["com.apple.calculator"]))
        .unwrap();
    let empty = store.create("empty-bot", &[]).unwrap();
    let master = "m".repeat(32);
    let rec = Arc::new(Recording::default());
    let handler: Arc<dyn ToolHandler> = Arc::new(CoreToolHandler::new().with_backend(rec.clone()));
    let policy = HttpPolicy::default()
        .with_bearer_token(&master)
        .unwrap()
        .with_client_tokens(store.clone());
    let running = Running::start(policy, handler);
    let addr = running.addr;
    let secret = created.token.clone();
    let auth = bearer(&secret);

    // Valid per-client token: initialize + tools/list succeed.
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#;
    let (status, _, text, _) = request(
        addr,
        "POST",
        "/mcp",
        &[("Authorization", &auth)],
        Some(init),
    );
    assert_eq!(status, 200, "{text}");
    assert!(!text.contains(&secret));
    assert_eq!(
        serde_json::from_str::<Value>(&text).unwrap()["result"]["serverInfo"]["name"],
        "goldendive"
    );
    let list = r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#;
    let (status, _, text, _) = request(
        addr,
        "POST",
        "/mcp",
        &[("Authorization", &auth)],
        Some(list),
    );
    assert_eq!(status, 200);
    assert_eq!(
        serde_json::from_str::<Value>(&text).unwrap()["result"]["tools"]
            .as_array()
            .unwrap()
            .len(),
        16
    );

    // Granted app is allowed; identity owner falls back to token:<id>:<client>.
    let (status, body, text) = rpc_call(
        addr,
        "/mcp",
        Some(&auth),
        &[("x-goldendive-client", "excel-bot")],
        "observe",
        json!({"app": "com.apple.calculator"}),
    );
    assert_eq!(status, 200, "{text}");
    assert_eq!(body["result"]["isError"], false, "{body}");
    let structured = &body["result"]["structuredContent"];
    assert_eq!(structured["app"], "com.apple.calculator");
    assert_eq!(
        structured["owner"],
        format!("token:{}:excel-bot", created.record.id).as_str()
    );
    assert_eq!(structured["token_id"], created.record.id.as_str());
    assert_eq!(rec.count("observe"), 1);
    assert!(!text.contains(&secret));

    // client label from query parameter.
    let (status, body, _) = rpc_call(
        addr,
        "/mcp?client=query-bot",
        Some(&auth),
        &[],
        "observe",
        json!({"app": "com.apple.calculator"}),
    );
    assert_eq!(status, 200);
    assert_eq!(
        body["result"]["structuredContent"]["owner"],
        format!("token:{}:query-bot", created.record.id).as_str()
    );
    // default label is "unknown".
    let (status, body, _) = rpc_call(
        addr,
        "/mcp",
        Some(&auth),
        &[],
        "observe",
        json!({"app": "com.apple.calculator"}),
    );
    assert_eq!(status, 200);
    assert_eq!(
        body["result"]["structuredContent"]["owner"],
        format!("token:{}:unknown", created.record.id).as_str()
    );
    assert_eq!(rec.count("observe"), 3);

    // Ungranted app is denied before backend dispatch with stable code.
    for (tool, arguments) in [
        ("observe", json!({"app": "com.apple.Notes"})),
        (
            "act",
            json!({"app": "com.apple.Notes", "steps": [{"click": [1, 2]}]}),
        ),
        (
            "act_together",
            json!({"plans": [
                {"cursor": "a", "app": "com.apple.calculator", "steps": [{"click": [1, 2]}]},
                {"cursor": "b", "app": "com.apple.Notes", "steps": [{"click": [3, 4]}]}
            ]}),
        ),
        ("observe", json!({})),
        ("run_task", json!({"text": "click 1 2"})),
    ] {
        let (status, body, text) = rpc_call(
            addr,
            "/mcp",
            Some(&auth),
            &[("x-goldendive-client", "excel-bot")],
            tool,
            arguments,
        );
        assert_eq!(status, 200, "{tool}: {text}");
        assert_eq!(body["result"]["isError"], true, "{tool}: {body}");
        let structured = &body["result"]["structuredContent"];
        assert_eq!(
            structured["error_code"], TOKEN_SCOPE_DENIED,
            "{tool}: {structured}"
        );
        assert_eq!(structured["reason"], "app_not_allowed", "{tool}");
        assert_eq!(structured["token_id"], created.record.id.as_str(), "{tool}");
        assert!(
            text.contains(TOKEN_SCOPE_DENIED),
            "{tool}: content text carries code"
        );
        assert!(!structured.to_string().contains("com.apple.calculator"));
    }
    assert_eq!(rec.count("observe"), 3, "denied observes must not dispatch");
    assert_eq!(rec.count("act"), 0, "denied acts must not dispatch");
    assert_eq!(rec.count("act_together"), 0);
    let (status, body, _) = rpc_call(
        addr,
        "/mcp",
        Some(&auth),
        &[],
        "observe",
        json!({"app": "com.apple.Notes"}),
    );
    assert_eq!(status, 200);
    assert_eq!(
        body["result"]["structuredContent"]["app"],
        "com.apple.Notes"
    );
    assert_eq!(
        body["result"]["structuredContent"]["resolved_app"],
        "com.apple.Notes"
    );

    // Granted act dispatches.
    let (status, body, _) = rpc_call(
        addr,
        "/mcp",
        Some(&auth),
        &[],
        "act",
        json!({"app": "com.apple.calculator", "steps": [{"click": [1, 2]}]}),
    );
    assert_eq!(status, 200);
    assert_eq!(body["result"]["isError"], false);
    assert_eq!(rec.count("act"), 1);

    // Empty allowlist denies every app.
    let empty_auth = bearer(&empty.token);
    let (status, body, _) = rpc_call(
        addr,
        "/mcp",
        Some(&empty_auth),
        &[],
        "observe",
        json!({"app": "com.apple.calculator"}),
    );
    assert_eq!(status, 200);
    assert_eq!(
        body["result"]["structuredContent"]["error_code"],
        TOKEN_SCOPE_DENIED
    );
    assert_eq!(rec.count("observe"), 3);

    // Non-MCP control routes reject per-client tokens with 403 token_scope_denied.
    for (method, path) in [
        ("GET", "/providers"),
        ("GET", "/agent/task"),
        ("POST", "/shutdown"),
        ("GET", "/status"),
        ("GET", "/unknown-route"),
    ] {
        let (status, headers, text, _) =
            request(addr, method, path, &[("Authorization", &auth)], None);
        assert_eq!(status, 403, "{method} {path}: {text}");
        let body: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(body["ok"], false);
        assert_eq!(body["error"]["code"], TOKEN_SCOPE_DENIED, "{path}");
        assert_eq!(
            headers.get("content-type").map(String::as_str),
            Some("application/json")
        );
    }
    // /health stays public on loopback.
    let (status, _, text, _) = request(addr, "GET", "/health", &[("Authorization", &auth)], None);
    assert_eq!(status, 200, "{text}");
    let (status, _, _, _) = request(addr, "GET", "/health", &[], None);
    assert_eq!(status, 200);

    // Master token behavior is unchanged on /mcp and control routes.
    let master_auth = bearer(&master);
    let (status, _, _, _) = request(
        addr,
        "GET",
        "/providers",
        &[("Authorization", &master_auth)],
        None,
    );
    assert_eq!(status, 200);
    let (status, body, _) = rpc_call(
        addr,
        "/mcp",
        Some(&master_auth),
        &[],
        "observe",
        json!({"app": "com.apple.Notes"}),
    );
    assert_eq!(status, 200);
    assert_eq!(body["result"]["isError"], false);

    // Missing auth with master configured -> 401 unauthorized JSON; invalid -> 401 invalid_token.
    let (status, headers, text, _) = request(addr, "POST", "/mcp", &[], Some(init));
    assert_eq!(status, 401);
    assert_eq!(
        headers.get("www-authenticate").map(String::as_str),
        Some("Bearer")
    );
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(body["ok"], false);
    assert_eq!(body["error"]["code"], "unauthorized");

    let bad_auth = bearer("gd_tok_not-a-real-token");
    let (status, _, text, _) = request(
        addr,
        "POST",
        "/mcp",
        &[("Authorization", &bad_auth)],
        Some(init),
    );
    assert_eq!(status, 401);
    assert_eq!(
        serde_json::from_str::<Value>(&text).unwrap()["error"]["code"],
        "invalid_token"
    );
    let (status, _, text, _) = request(
        addr,
        "POST",
        "/mcp",
        &[("Authorization", &auth), ("Authorization", &auth)],
        Some(init),
    );
    assert_eq!(status, 401);
    assert_eq!(
        serde_json::from_str::<Value>(&text).unwrap()["error"]["code"],
        "invalid_token"
    );

    running.stop();
}

#[test]
fn client_token_hot_reload_revoke_corrupt_fail_closed_and_open_default() {
    let dir = TempDir::new("reload");
    let path = dir.path().join("tokens.json");
    let store = TokenStore::new(&path);
    let created = store.create("bot", &[]).unwrap();
    let rec = Arc::new(Recording::default());
    let handler: Arc<dyn ToolHandler> = Arc::new(CoreToolHandler::new().with_backend(rec.clone()));
    // No master token: local no-auth clients stay open (case 1); invalid bearers still 401.
    let policy = HttpPolicy::default().with_client_tokens(store.clone());
    let running = Running::start(policy, handler);
    let addr = running.addr;
    let auth = bearer(&created.token);
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;

    let (status, _, _, _) = request(addr, "POST", "/mcp", &[], Some(init));
    assert_eq!(status, 200, "no-auth local default stays open");
    let (status, _, _, _) = request(addr, "GET", "/providers", &[], None);
    assert_eq!(status, 200);

    let (status, _, _, _) = request(
        addr,
        "POST",
        "/mcp",
        &[("Authorization", &auth)],
        Some(init),
    );
    assert_eq!(status, 200);
    let (_, body, _) = rpc_call(
        addr,
        "/mcp",
        Some(&auth),
        &[],
        "observe",
        json!({"app": "com.apple.calculator"}),
    );
    assert_eq!(
        body["result"]["structuredContent"]["error_code"],
        TOKEN_SCOPE_DENIED
    );

    // Hot reload: grant takes effect without restart.
    store
        .grant(&created.record.id, &apps(&["com.apple.calculator"]))
        .unwrap();
    let (_, body, _) = rpc_call(
        addr,
        "/mcp",
        Some(&auth),
        &[],
        "observe",
        json!({"app": "com.apple.calculator"}),
    );
    assert_eq!(body["result"]["isError"], false, "{body}");
    assert_eq!(rec.count("observe"), 1);

    // Hot reload: revoke-app takes effect immediately.
    store
        .revoke_app(&created.record.id, &apps(&["com.apple.calculator"]))
        .unwrap();
    let (_, body, _) = rpc_call(
        addr,
        "/mcp",
        Some(&auth),
        &[],
        "observe",
        json!({"app": "com.apple.calculator"}),
    );
    assert_eq!(
        body["result"]["structuredContent"]["error_code"],
        TOKEN_SCOPE_DENIED
    );
    store
        .grant(&created.record.id, &apps(&["com.apple.calculator"]))
        .unwrap();

    // Corrupt store fails closed for all client tokens (no stale cache).
    let good = fs::read_to_string(&path).unwrap();
    fs::write(&path, "{corrupt").unwrap();
    let (status, _, text, _) = request(
        addr,
        "POST",
        "/mcp",
        &[("Authorization", &auth)],
        Some(init),
    );
    assert_eq!(status, 401);
    assert_eq!(
        serde_json::from_str::<Value>(&text).unwrap()["error"]["code"],
        "invalid_token"
    );
    // Local no-auth clients still work with a corrupt token file.
    let (status, _, _, _) = request(addr, "POST", "/mcp", &[], Some(init));
    assert_eq!(status, 200);

    // Restore, then revoke token entirely.
    fs::write(&path, &good).unwrap();
    let (status, _, _, _) = request(
        addr,
        "POST",
        "/mcp",
        &[("Authorization", &auth)],
        Some(init),
    );
    assert_eq!(status, 200);
    store.revoke(&created.record.id).unwrap();
    let (status, _, text, _) = request(
        addr,
        "POST",
        "/mcp",
        &[("Authorization", &auth)],
        Some(init),
    );
    assert_eq!(status, 401);
    assert_eq!(
        serde_json::from_str::<Value>(&text).unwrap()["error"]["code"],
        "invalid_token"
    );
    // Revoked/invalid bearer is rejected even though no master is configured (case 5).
    let (status, _, text, _) = request(
        addr,
        "POST",
        "/mcp",
        &[("Authorization", "Bearer totally-bogus")],
        Some(init),
    );
    assert_eq!(status, 401);
    assert_eq!(
        serde_json::from_str::<Value>(&text).unwrap()["error"]["code"],
        "invalid_token"
    );

    // Newly created token works immediately.
    let fresh = store
        .create("fresh", &apps(&["com.apple.calculator"]))
        .unwrap();
    let fresh_auth = bearer(&fresh.token);
    let (status, _, _, _) = request(
        addr,
        "POST",
        "/mcp",
        &[("Authorization", &fresh_auth)],
        Some(init),
    );
    assert_eq!(status, 200);
    let (_, body, _) = rpc_call(
        addr,
        "/mcp",
        Some(&fresh_auth),
        &[],
        "observe",
        json!({"app": "com.apple.calculator"}),
    );
    assert_eq!(body["result"]["isError"], false);
    running.stop();
}

#[test]
fn direct_core_handler_identity_scope_and_execute_action() {
    let rec = Arc::new(Recording::default());
    let handler = CoreToolHandler::new().with_backend(rec.clone());
    let identity = CallIdentity::client(
        "tok_1234",
        "bot",
        &apps(&["com.apple.calculator"]),
        "excel-bot",
    );
    assert_eq!(identity.owner.as_deref(), Some("token:tok_1234:excel-bot"));
    assert_eq!(
        CallIdentity::client("tok_1", "bot", &[], "")
            .owner
            .as_deref(),
        Some("token:tok_1:unknown")
    );
    assert_eq!(
        CallIdentity::client("tok_1", "bot", &[], "bad\nlabel")
            .owner
            .as_deref(),
        Some("token:tok_1:badlabel")
    );

    let allowed = dispatch_with_identity(
        &handler,
        "observe",
        &json!({"app": "com.apple.calculator"}),
        &identity,
    );
    assert!(!allowed.is_error, "{}", allowed.content);
    let structured = allowed.structured_content.as_ref().unwrap();
    assert_eq!(structured["owner"], "token:tok_1234:excel-bot");
    assert_eq!(structured["token_id"], "tok_1234");
    assert_eq!(rec.count("observe"), 1);

    let denied = dispatch_with_identity(
        &handler,
        "observe",
        &json!({"app": "com.apple.Notes"}),
        &identity,
    );
    assert!(denied.is_error);
    assert_eq!(
        denied.structured_content.as_ref().unwrap()["error_code"],
        TOKEN_SCOPE_DENIED
    );
    assert_eq!(rec.count("observe"), 1);

    let run_task = dispatch_with_identity(
        &handler,
        "run_task",
        &json!({"text": "click 1 2"}),
        &identity,
    );
    assert!(run_task.is_error);
    assert_eq!(
        run_task.structured_content.as_ref().unwrap()["error_code"],
        TOKEN_SCOPE_DENIED
    );

    // execute_action falls back to the catalog action's app ("system"), which is
    // not in this token's allowlist; an explicit input.app supersedes it.
    let action_denied = dispatch_with_identity(
        &handler,
        "execute_action",
        &json!({"action_id": "core.appearance"}),
        &identity,
    );
    assert!(action_denied.is_error);
    assert_eq!(
        action_denied.structured_content.as_ref().unwrap()["error_code"],
        TOKEN_SCOPE_DENIED
    );
    let action_allowed = dispatch_with_identity(
        &handler,
        "execute_action",
        &json!({"action_id": "core.appearance", "input": {"app": "com.apple.calculator"}}),
        &identity,
    );
    assert!(!action_allowed.is_error, "{}", action_allowed.content);
    assert_eq!(rec.count("execute_action"), 1);

    // Default/unscoped identity keeps existing behavior (no owner injection).
    let unscoped = dispatch_with_identity(
        &handler,
        "observe",
        &json!({"app": "com.apple.Notes"}),
        &CallIdentity::default(),
    );
    assert!(!unscoped.is_error);
    assert!(unscoped
        .structured_content
        .as_ref()
        .unwrap()
        .get("owner")
        .is_none());
    assert_eq!(rec.count("observe"), 2);
}
