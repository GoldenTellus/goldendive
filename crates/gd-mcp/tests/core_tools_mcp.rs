mod support;

use std::sync::{Arc, Mutex};

use gd_core::FakeExecutor;
use gd_mcp::core_tools::CoreBackend;
use gd_mcp::live::LiveRuntimeBackend;
use gd_mcp::{CoreToolHandler, ToolError};
use gd_protocol::Mode;
use serde_json::{json, Value};
use support::core_tools::{call, error_code, executor, fail, ok, FakeRunner, TempHome};

#[test]
fn mcp_execute_action_routes_core_appearance_and_files_to_core_executor() {
    let home = TempHome::new("mcp-route");
    home.file("Desktop/notes/a.txt", "a");
    home.file("Desktop/old.txt", "old");
    let runner = FakeRunner::new(vec![ok("false"), ok("true"), ok("true")]);
    let core = executor(&runner, &home.home);
    let runtime =
        LiveRuntimeBackend::new(Arc::new(FakeExecutor::new())).with_core_tools(Arc::new(core));
    let handler = CoreToolHandler::new()
        .with_mode(Mode::Background)
        .with_backend(Arc::new(runtime));

    let dark = call(
        &handler,
        "execute_action",
        json!({"action_id": "core.appearance", "input": {"mode": "dark"}}),
    );
    assert!(!dark.is_error, "{}", dark.content);
    let structured = dark.structured_content.unwrap();
    assert_eq!(structured["action_id"], "core.appearance");
    assert_eq!(structured["tool"], "system_appearance");
    assert_eq!(structured["mode"], "dark");
    assert_eq!(structured["readback"]["verified"], true);
    assert_eq!(
        structured["summary"],
        "appearance set to dark (readback confirmed)"
    );
    assert_eq!(runner.calls().len(), 3);

    let listed = call(
        &handler,
        "execute_action",
        json!({"action_id": "core.files", "input": {"action": "list", "path": "notes"}}),
    );
    assert!(!listed.is_error, "{}", listed.content);
    let structured = listed.structured_content.unwrap();
    assert_eq!(structured["action_id"], "core.files");
    assert_eq!(structured["action"], "list");
    assert_eq!(structured["count"], 1);
    assert_eq!(structured["entries"][0]["name"], "a.txt");
    assert_eq!(structured["readback"]["verified"], true);

    let renamed = call(
        &handler,
        "execute_action",
        json!({
            "action_id": "core.files",
            "input": {"action": "rename", "renames": [{"from": "old.txt", "to": "new.txt"}]}
        }),
    );
    assert!(!renamed.is_error, "{}", renamed.content);
    let structured = renamed.structured_content.unwrap();
    assert_eq!(structured["action"], "rename");
    assert_eq!(structured["readback"]["verified"], true);
    assert!(home.desktop().join("new.txt").exists());

    let hand = call(
        &handler,
        "execute_action",
        json!({"action_id": "core.hand_to_user", "input": {"reason": "verify"}}),
    );
    assert!(!hand.is_error, "{}", hand.content);
    assert_eq!(hand.structured_content.unwrap()["paused"], true);
    assert_eq!(runner.calls().len(), 3);
}

#[test]
fn mcp_execute_action_core_errors_unknown_and_unwired_actions() {
    let home = TempHome::new("mcp-errors");
    let runner = FakeRunner::new(vec![fail(1, "Not authorized")]);
    let core = executor(&runner, &home.home);
    let runtime =
        LiveRuntimeBackend::new(Arc::new(FakeExecutor::new())).with_core_tools(Arc::new(core));
    let handler = CoreToolHandler::new()
        .with_mode(Mode::Background)
        .with_backend(Arc::new(runtime));

    let denied = call(
        &handler,
        "execute_action",
        json!({"action_id": "core.appearance", "input": {"mode": "dark"}}),
    );
    assert_eq!(error_code(&denied), "permission_denied");

    for id in ["core.unknown", "core.nope"] {
        let unknown = call(
            &handler,
            "execute_action",
            json!({"action_id": id, "input": {}}),
        );
        assert_eq!(error_code(&unknown), "action_not_found", "{id}");
    }

    for id in [
        "canvas.detect",
        "desk.status",
        "point.capture",
        "providers.list",
    ] {
        let result = call(&handler, "execute_action", json!({"action_id": id}));
        assert_eq!(error_code(&result), "capability_unavailable", "{id}");
    }

    // Without a wired core backend the existing capability_unavailable remains.
    let unwired = LiveRuntimeBackend::new(Arc::new(FakeExecutor::new()));
    let handler = CoreToolHandler::new()
        .with_mode(Mode::Background)
        .with_backend(Arc::new(unwired));
    let result = call(
        &handler,
        "execute_action",
        json!({"action_id": "core.appearance", "input": {"mode": "dark"}}),
    );
    assert_eq!(error_code(&result), "capability_unavailable");
}

#[derive(Default)]
struct MarkerBackend {
    calls: Mutex<Vec<(String, Value)>>,
}

impl CoreBackend for MarkerBackend {
    fn execute(&self, action_id: &str, input: &Value) -> Result<Value, ToolError> {
        self.calls
            .lock()
            .unwrap()
            .push((action_id.to_string(), input.clone()));
        Ok(json!({
            "action_id": action_id,
            "summary": "marker executed",
            "readback": {"verified": true, "input": input},
        }))
    }
}

#[test]
fn mcp_execute_action_passes_input_to_injected_core_backend() {
    let backend = Arc::new(MarkerBackend::default());
    let runtime =
        LiveRuntimeBackend::new(Arc::new(FakeExecutor::new())).with_core_tools(backend.clone());
    let handler = CoreToolHandler::new()
        .with_mode(Mode::Background)
        .with_backend(Arc::new(runtime));
    let result = call(
        &handler,
        "execute_action",
        json!({
            "action_id": "core.keynote",
            "input": {"action": "update_chart", "chart_type": "bar", "legend": true}
        }),
    );
    assert!(!result.is_error, "{}", result.content);
    assert_eq!(result.content, "marker executed");
    let structured = result.structured_content.unwrap();
    assert_eq!(structured["action_id"], "core.keynote");
    assert_eq!(structured["readback"]["verified"], true);
    let calls = backend.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "core.keynote");
    assert_eq!(
        calls[0].1,
        json!({"action": "update_chart", "chart_type": "bar", "legend": true})
    );

    // Readonly and guide gates still apply before core dispatch.
    let readonly = CoreToolHandler::new()
        .with_mode(Mode::Background)
        .with_readonly(true)
        .with_backend(Arc::new(
            LiveRuntimeBackend::new(Arc::new(FakeExecutor::new())).with_core_tools(backend.clone()),
        ));
    let blocked = call(
        &readonly,
        "execute_action",
        json!({"action_id": "core.files", "input": {"action": "list", "path": "Desktop"}}),
    );
    assert_eq!(error_code(&blocked), "blocked_readonly");
    let guide = CoreToolHandler::new()
        .with_mode(Mode::Guide)
        .with_backend(Arc::new(
            LiveRuntimeBackend::new(Arc::new(FakeExecutor::new())).with_core_tools(backend.clone()),
        ));
    let blocked_guide = call(
        &guide,
        "execute_action",
        json!({"action_id": "core.appearance", "input": {"mode": "dark"}}),
    );
    assert_eq!(error_code(&blocked_guide), "blocked_guide");
    assert_eq!(backend.calls.lock().unwrap().len(), 1);
}
