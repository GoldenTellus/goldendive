use std::sync::{Arc, Mutex};

use gd_config::{Config, ProviderConfig};
use gd_core::PlanGroup;
use gd_discovery::ActionSpec;
use gd_mcp::helper_backend::{is_helper_op_allowed_for_mcp, HelperBackend, MCP_DENIED_HELPER_OPS};
use gd_mcp::runtime::{ActRequest, ObserveRequest, RuntimeBackend, TaskRequest};
use gd_mcp::{dispatch, CoreToolHandler, ToolError, ToolResult};
use gd_platform::{HelperReply, HelperRequest, PlatformError};
use gd_protocol::Mode;
use gd_safety::EgressPolicy;
use serde_json::{json, Value};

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
}

impl RuntimeBackend for Recording {
    fn status(&self) -> Result<Value, ToolError> {
        self.record("status", json!({}));
        Ok(json!({"summary": "runtime ready", "ready": true}))
    }
    fn observe(&self, request: ObserveRequest) -> Result<Value, ToolError> {
        self.record(
            "observe",
            json!({"app": request.app, "screenshot": request.screenshot, "ocr": request.ocr, "max_width": request.max_width}),
        );
        Ok(json!({"summary": "observed", "text": "0 window Safari"}))
    }
    fn act(&self, request: ActRequest) -> Result<Value, ToolError> {
        let ops: Vec<String> = request.plan.steps.iter().map(|s| s.op.clone()).collect();
        self.record(
            "act",
            json!({
                "app": request.app,
                "ops": ops,
                "mode": request.plan.mode.as_str(),
                "until": format!("{:?}", request.plan.until),
                "raw": request.raw,
            }),
        );
        Ok(json!({"summary": "acted", "effect": "confirmed"}))
    }
    fn act_together(&self, group: PlanGroup, _raw: Value) -> Result<Value, ToolError> {
        let plans: Vec<Value> = group
            .plans
            .iter()
            .map(|plan| {
                json!({
                    "cursor": plan.cursor,
                    "app": plan.app,
                    "ops": plan.steps.iter().map(|s| s.op.clone()).collect::<Vec<_>>(),
                })
            })
            .collect();
        self.record("act_together", json!({"plans": plans}));
        Ok(json!({"summary": "together", "plans": group.plans.len()}))
    }
    fn point(&self, instruction: &str) -> Result<Value, ToolError> {
        self.record("point", json!({"instruction": instruction}));
        Ok(json!({"summary": "pointed"}))
    }
    fn run_task(&self, request: TaskRequest) -> Result<Value, ToolError> {
        self.record(
            "run_task",
            json!({
                "text": request.text,
                "mode": request.mode.as_str(),
                "provider": request.provider,
                "decider": request.decider,
            }),
        );
        Ok(json!({"summary": "task started", "id": "t1"}))
    }
    fn task_status(&self, id: &str) -> Result<Value, ToolError> {
        self.record("task_status", json!({"id": id}));
        Ok(json!({"summary": "running", "id": id}))
    }
    fn wait_task(&self, id: &str, timeout_s: Option<f64>) -> Result<Value, ToolError> {
        self.record("wait_task", json!({"id": id, "timeout_s": timeout_s}));
        Ok(json!({"summary": "done", "id": id}))
    }
    fn tasks(&self) -> Result<Value, ToolError> {
        self.record("tasks", json!({}));
        Ok(json!({"summary": "1 task", "tasks": [{"id": "t1"}]}))
    }
    fn stop(&self) -> Result<Value, ToolError> {
        self.record("stop", json!({}));
        Ok(json!({"summary": "stopped"}))
    }
    fn set_mode(&self, mode: Mode) -> Result<Value, ToolError> {
        self.record("set_mode", json!({"mode": mode.as_str()}));
        Ok(json!({"summary": "mode set", "mode": mode.as_str()}))
    }
    fn decide(&self, questions: &[Value]) -> Result<Value, ToolError> {
        self.record("decide", json!({"questions": questions}));
        Ok(json!({"summary": "answered"}))
    }
    fn execute_action(&self, action: &ActionSpec, input: &Value) -> Result<Value, ToolError> {
        self.record(
            "execute_action",
            json!({"id": action.id, "mutating": action.mutating, "input": input}),
        );
        Ok(json!({"summary": "action done"}))
    }
}

fn call(handler: &CoreToolHandler, name: &str, args: Value) -> ToolResult {
    dispatch(handler, name, &args)
}

fn error_code(result: &ToolResult) -> String {
    assert!(result.is_error, "expected error, got: {}", result.content);
    result.structured_content.as_ref().unwrap()["error"]["code"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn default_handler_discovers_catalog_and_reports_unwired_capabilities() {
    let handler = CoreToolHandler::new();
    let apps = call(&handler, "list_apps", json!({}));
    assert!(!apps.is_error);
    let structured = apps.structured_content.as_ref().unwrap();
    let names = structured["apps"].as_array().unwrap();
    assert!(names.iter().any(|app| app == "system"));
    assert!(names.iter().any(|app| app == "providers"));
    assert_eq!(structured["count"].as_u64().unwrap() as usize, names.len());

    let search = call(&handler, "search_actions", json!({"query": "appearance"}));
    assert!(!search.is_error);
    assert!(search.structured_content.as_ref().unwrap()["actions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|action| action["id"] == "core.appearance"));
    let all = call(&handler, "search_actions", json!({"query": ""}));
    assert!(
        all.structured_content.as_ref().unwrap()["count"]
            .as_u64()
            .unwrap()
            > 10
    );

    let guide = call(
        &handler,
        "get_action_guide",
        json!({"action_id": "core.appearance"}),
    );
    assert!(!guide.is_error);
    assert!(guide.content.contains("dark"));
    let missing = call(&handler, "get_action_guide", json!({"action_id": "nope"}));
    assert_eq!(error_code(&missing), "action_not_found");

    let missing_arg = call(&handler, "observe", json!({}));
    assert_eq!(error_code(&missing_arg), "invalid_args");
    assert!(missing_arg.content.contains("arguments.app"));
    let extra = call(
        &handler,
        "observe",
        json!({"app": "Safari", "extra": "secret-value"}),
    );
    assert_eq!(error_code(&extra), "invalid_args");
    assert!(!extra.content.contains("secret-value"));
    let wrong_type = call(&handler, "observe", json!({"app": 42}));
    assert_eq!(error_code(&wrong_type), "invalid_args");
    let unknown = call(&handler, "bogus", json!({}));
    assert_eq!(error_code(&unknown), "unknown_tool");

    for (name, args) in [
        ("status", json!({})),
        ("observe", json!({"app": "Safari"})),
        (
            "act",
            json!({"app": "Safari", "steps": [{"click": [1, 2]}]}),
        ),
        ("point", json!({"instruction": "the button"})),
        ("tasks", json!({})),
        ("stop", json!({})),
    ] {
        let result = call(&handler, name, args);
        assert_eq!(error_code(&result), "capability_unavailable", "{name}");
    }
    let drive = call(&handler, "set_mode", json!({"mode": "drive"}));
    assert_eq!(error_code(&drive), "drive_consent_required");
    let guide_mode = call(&handler, "set_mode", json!({"mode": "guide"}));
    assert_eq!(error_code(&guide_mode), "capability_unavailable");
    let empty_steps = call(&handler, "act", json!({"app": "Safari", "steps": []}));
    assert_eq!(error_code(&empty_steps), "invalid_args");
    let bad_step = call(&handler, "act", json!({"app": "Safari", "steps": [{}]}));
    assert_eq!(error_code(&bad_step), "invalid_args");
    let bad_timeout = call(&handler, "wait_task", json!({"id": "t1", "timeout_s": -1}));
    assert_eq!(error_code(&bad_timeout), "invalid_args");
    let bad_width = call(
        &handler,
        "observe",
        json!({"app": "Safari", "max_width": 0}),
    );
    assert_eq!(error_code(&bad_width), "invalid_args");
    let one_plan = call(
        &handler,
        "act_together",
        json!({"plans": [{"cursor": "a", "app": "Safari", "steps": [{"click": [1, 2]}]}]}),
    );
    assert_eq!(error_code(&one_plan), "invalid_args");
    let duplicate = call(
        &handler,
        "act_together",
        json!({"plans": [
            {"cursor": "a", "app": "Safari", "steps": [{"click": [1, 2]}]},
            {"cursor": "a", "app": "Safari", "steps": [{"click": [1, 2]}]}
        ]}),
    );
    assert_eq!(error_code(&duplicate), "invalid_args");
}

#[test]
fn guide_and_readonly_modes_block_mutating_tools() {
    let handler = CoreToolHandler::new().with_mode(Mode::Guide);
    let guide_act = call(
        &handler,
        "act",
        json!({"app": "Safari", "steps": [{"click": [1, 2]}]}),
    );
    assert_eq!(error_code(&guide_act), "blocked_guide");
    let guide_say = call(
        &handler,
        "act",
        json!({"app": "Safari", "steps": [{"say": "hi"}]}),
    );
    assert_eq!(error_code(&guide_say), "capability_unavailable");
    let guide_exec = call(
        &handler,
        "execute_action",
        json!({"action_id": "core.appearance", "input": {}}),
    );
    assert_eq!(error_code(&guide_exec), "blocked_guide");
    let guide_read = call(
        &handler,
        "execute_action",
        json!({"action_id": "providers.list"}),
    );
    assert_eq!(error_code(&guide_read), "capability_unavailable");

    let readonly = CoreToolHandler::new().with_readonly(true);
    let blocked = call(
        &readonly,
        "act",
        json!({"app": "Safari", "steps": [{"click": [1, 2]}]}),
    );
    assert_eq!(error_code(&blocked), "blocked_readonly");
    let blocked_exec = call(
        &readonly,
        "execute_action",
        json!({"action_id": "core.appearance"}),
    );
    assert_eq!(error_code(&blocked_exec), "blocked_readonly");
    let read_only = call(
        &readonly,
        "act",
        json!({"app": "Safari", "steps": [{"wait": true}]}),
    );
    assert_eq!(error_code(&read_only), "capability_unavailable");
}

#[test]
fn egress_allowlist_denies_and_never_falls_back() {
    let backend = Arc::new(Recording::default());
    let egress = EgressPolicy::new(["openai"], ["local", "loose"], false, false);
    let handler = CoreToolHandler::new()
        .with_egress(egress)
        .with_backend(backend.clone());

    let ok = call(
        &handler,
        "run_task",
        json!({"text": "open settings", "provider": "openai", "decider": "local"}),
    );
    assert!(!ok.is_error);
    assert_eq!(ok.content, "task started");
    let calls = backend.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "run_task");
    assert_eq!(calls[0].1["provider"], "openai");
    assert_eq!(calls[0].1["decider"], "local");
    assert_eq!(calls[0].1["mode"], "dry-run");

    for args in [
        json!({"text": "x", "provider": "raixis:hosted"}),
        json!({"text": "x", "decider": "jev"}),
    ] {
        let denied = call(&handler, "run_task", args);
        assert_eq!(error_code(&denied), "egress_denied");
    }
    assert_eq!(backend.calls().len(), 1, "denied calls never reach backend");
    let drive = call(&handler, "run_task", json!({"text": "x", "mode": "drive"}));
    assert_eq!(error_code(&drive), "drive_consent_required");

    let loopback_backend = Arc::new(Recording::default());
    let loopback = CoreToolHandler::new()
        .with_egress(EgressPolicy::new(
            Vec::<String>::new(),
            Vec::<String>::new(),
            true,
            false,
        ))
        .with_loopback_caller(true)
        .with_backend(loopback_backend.clone());
    assert!(
        !call(
            &loopback,
            "run_task",
            json!({"text": "x", "provider": "ollama"})
        )
        .is_error
    );
    let strict = CoreToolHandler::new()
        .with_egress(EgressPolicy::new(
            Vec::<String>::new(),
            Vec::<String>::new(),
            true,
            false,
        ))
        .with_loopback_caller(false)
        .with_backend(loopback_backend);
    assert_eq!(
        error_code(&call(
            &strict,
            "run_task",
            json!({"text": "x", "provider": "ollama"})
        )),
        "egress_denied"
    );

    let config = Config {
        providers: vec![ProviderConfig {
            name: "configured".into(),
            base_url: "https://example.test/v1".into(),
            model: "m".into(),
            api_key_env: None,
            convention: String::new(),
            stream: true,
            live: false,
        }],
        allowed_providers: vec!["extra".into()],
        allowed_deciders: vec!["d1".into()],
        ..Config::default()
    };
    let from_config = CoreToolHandler::from_config(gd_discovery::default_catalog(), &config)
        .with_loopback_caller(false)
        .with_backend(Arc::new(Recording::default()));
    assert!(
        !call(
            &from_config,
            "run_task",
            json!({"text": "x", "provider": "configured"})
        )
        .is_error
    );
    assert!(
        !call(
            &from_config,
            "run_task",
            json!({"text": "x", "provider": "extra", "decider": "d1"})
        )
        .is_error
    );
    assert_eq!(
        error_code(&call(
            &from_config,
            "run_task",
            json!({"text": "x", "provider": "other"})
        )),
        "egress_denied"
    );
}

#[test]
fn runtime_backend_routes_all_tools() {
    let backend = Arc::new(Recording::default());
    let handler = CoreToolHandler::new().with_backend(backend.clone());

    assert!(!call(&handler, "status", json!({})).is_error);
    let observe = call(
        &handler,
        "observe",
        json!({"app": "Safari", "screenshot": true, "ocr": true, "max_width": 1280}),
    );
    assert_eq!(observe.content, "observed");
    assert_eq!(
        observe.structured_content.unwrap()["text"],
        "0 window Safari"
    );

    let act = call(
        &handler,
        "act",
        json!({
            "app": "Safari",
            "steps": [{"click": [10, 20]}, {"type": "hi"}, {"wait": true}],
            "until": {"ax_contains": "Done"},
            "timeout_ms": 1500
        }),
    );
    assert_eq!(act.content, "acted");
    assert!(!act.is_error);

    let together = call(
        &handler,
        "act_together",
        json!({"plans": [
            {"cursor": "left", "app": "Safari", "steps": [{"click": [1, 2]}]},
            {"cursor": "right", "app": "Notes", "steps": [{"key": "a"}]}
        ]}),
    );
    assert_eq!(together.content, "together");
    assert_eq!(together.structured_content.unwrap()["plans"], 2);

    assert_eq!(
        call(&handler, "point", json!({"instruction": "the icon"})).content,
        "pointed"
    );
    assert_eq!(
        call(&handler, "task_status", json!({"id": "t1"})).content,
        "running"
    );
    assert_eq!(
        call(&handler, "wait_task", json!({"id": "t1", "timeout_s": 2.5})).content,
        "done"
    );
    assert_eq!(call(&handler, "tasks", json!({})).content, "1 task");
    assert_eq!(call(&handler, "stop", json!({})).content, "stopped");
    assert_eq!(
        call(
            &handler,
            "decide",
            json!({"questions": [{"name": "ok", "kind": "predicate"}]})
        )
        .content,
        "answered"
    );
    let mode = call(&handler, "set_mode", json!({"mode": "background"}));
    assert_eq!(mode.content, "mode set");
    assert_eq!(handler.mode(), Mode::Background);
    let exec = call(
        &handler,
        "execute_action",
        json!({"action_id": "core.appearance", "input": {"mode": "dark"}}),
    );
    assert_eq!(exec.content, "action done");

    let calls = backend.calls();
    let by_name = |name: &str| {
        calls
            .iter()
            .filter(|(call, _)| call == name)
            .map(|(_, value)| value.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(by_name("status").len(), 1);
    assert_eq!(by_name("observe")[0]["app"], "Safari");
    assert_eq!(by_name("observe")[0]["screenshot"], true);
    assert_eq!(by_name("observe")[0]["max_width"], 1280);
    assert_eq!(
        by_name("act")[0]["ops"],
        json!(["pointer.click", "text.type", "wait.duration"])
    );
    assert_eq!(by_name("act")[0]["mode"], "dry-run");
    assert_eq!(by_name("act")[0]["until"], "Some(AxContains(\"Done\"))");
    assert_eq!(by_name("act")[0]["raw"]["timeout_ms"], 1500);
    let group = &by_name("act_together")[0]["plans"];
    assert_eq!(group[0]["cursor"], "left");
    assert_eq!(group[0]["ops"], json!(["pointer.click"]));
    assert_eq!(group[1]["cursor"], "right");
    assert_eq!(group[1]["ops"], json!(["key.chord"]));
    assert_eq!(by_name("wait_task")[0]["timeout_s"], 2.5);
    assert_eq!(by_name("set_mode")[0]["mode"], "background");
    assert_eq!(by_name("execute_action")[0]["id"], "core.appearance");
    assert_eq!(by_name("execute_action")[0]["mutating"], true);
    assert_eq!(by_name("execute_action")[0]["input"]["mode"], "dark");

    let guide_handler = CoreToolHandler::new()
        .with_mode(Mode::Guide)
        .with_backend(backend);
    assert_eq!(
        error_code(&call(
            &guide_handler,
            "act",
            json!({"app": "Safari", "steps": [{"click": [1, 2]}]})
        )),
        "blocked_guide"
    );
}

#[test]
fn helper_backend_exposes_only_readonly_ops() {
    for denied in MCP_DENIED_HELPER_OPS {
        assert!(!is_helper_op_allowed_for_mcp(denied), "{denied}");
    }
    for op in [
        "act", "click", "type", "key", "reset", "shutdown", "quit", "drag", "scroll",
    ] {
        assert!(!is_helper_op_allowed_for_mcp(op), "{op}");
    }
    for allowed in [
        "ping",
        "health",
        "ax",
        "query",
        "element",
        "frame",
        "hash",
        "windows",
        "window",
        "pid",
        "ax.directory",
        "ax.directory.local",
        "ax.directory.window",
        "ax.query",
        "ax.controls",
        "ax.controls.table",
    ] {
        assert!(is_helper_op_allowed_for_mcp(allowed), "{allowed}");
    }

    let seen: Arc<Mutex<Vec<HelperRequest>>> = Arc::new(Mutex::new(Vec::new()));
    let recorder = seen.clone();
    let backend = HelperBackend::new(
        move |request: HelperRequest| -> Result<HelperReply, PlatformError> {
            recorder.lock().unwrap().push(request.clone());
            let payload = match request.op.as_str() {
                "health" => json!({"pid": 7, "accessibility": true, "screenRecording": false}),
                "ax" => json!({"text": "0 window Safari"}),
                _ => json!({}),
            };
            Ok(HelperReply {
                id: request.id,
                ok: true,
                code: None,
                error: None,
                payload: payload.as_object().cloned().unwrap_or_default(),
            })
        },
    );
    let handler = CoreToolHandler::new().with_backend(Arc::new(backend));

    let status = call(&handler, "status", json!({}));
    assert!(!status.is_error);
    let structured = status.structured_content.unwrap();
    assert_eq!(structured["source"], "helper");
    assert_eq!(structured["helper"]["pid"], 7);

    let observe = call(&handler, "observe", json!({"app": "Safari"}));
    assert!(!observe.is_error);
    assert_eq!(
        observe.structured_content.unwrap()["text"],
        "0 window Safari"
    );

    let before = seen.lock().unwrap().len();
    let screenshot = call(
        &handler,
        "observe",
        json!({"app": "Safari", "screenshot": true}),
    );
    assert_eq!(error_code(&screenshot), "unsupported");
    let ocr = call(&handler, "observe", json!({"app": "Safari", "ocr": true}));
    assert_eq!(error_code(&ocr), "unsupported");
    assert_eq!(
        seen.lock().unwrap().len(),
        before,
        "refused ops never reach helper"
    );

    let mode = call(&handler, "set_mode", json!({"mode": "guide"}));
    assert_eq!(error_code(&mode), "helper_denied");
    assert_eq!(
        seen.lock().unwrap().len(),
        before,
        "mode op never reaches helper"
    );
    assert_eq!(
        error_code(&call(
            &handler,
            "act",
            json!({"app": "Safari", "steps": [{"click": [1, 2]}]})
        )),
        "capability_unavailable"
    );
    assert_eq!(
        error_code(&call(
            &handler,
            "execute_action",
            json!({"action_id": "core.appearance"})
        )),
        "capability_unavailable"
    );
    let ops: Vec<String> = seen
        .lock()
        .unwrap()
        .iter()
        .map(|request| request.op.clone())
        .collect();
    assert_eq!(ops, vec!["health", "ax"]);
    assert!(ops.iter().all(|op| is_helper_op_allowed_for_mcp(op)));
}

#[test]
fn helper_errors_map_to_structured_tool_errors() {
    let fail = HelperBackend::new(
        |request: HelperRequest| -> Result<HelperReply, PlatformError> {
            Ok(HelperReply {
                id: request.id,
                ok: false,
                code: Some("permission".into()),
                error: Some("permission denied\nline2".into()),
                payload: Default::default(),
            })
        },
    );
    let handler = CoreToolHandler::new().with_backend(Arc::new(fail));
    let result = call(&handler, "status", json!({}));
    assert_eq!(error_code(&result), "helper_permission");
    assert!(!result.content.contains('\n'));

    let io = HelperBackend::new(
        |_request: HelperRequest| -> Result<HelperReply, PlatformError> {
            Err(PlatformError::Io("socket closed".into()))
        },
    );
    let handler = CoreToolHandler::new().with_backend(Arc::new(io));
    assert_eq!(
        error_code(&call(&handler, "status", json!({}))),
        "helper_io"
    );

    let mismatch = HelperBackend::new(
        |request: HelperRequest| -> Result<HelperReply, PlatformError> {
            Ok(HelperReply {
                id: request.id + 1,
                ok: true,
                code: None,
                error: None,
                payload: Default::default(),
            })
        },
    );
    let handler = CoreToolHandler::new().with_backend(Arc::new(mismatch));
    assert_eq!(
        error_code(&call(&handler, "status", json!({}))),
        "helper_protocol"
    );
}
