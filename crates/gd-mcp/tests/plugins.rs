use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use gd_discovery::{default_catalog, CATALOG_VERSION};
use gd_mcp::{dispatch, CoreToolHandler, ToolResult};
use gd_plugin::{
    CompositeExecutor, ExcelExecutor, JianyingExecutor, PluginRegistry, PluginRuntime,
};
use gd_protocol::Mode;
use serde_json::{json, Value};

static NEXT: AtomicU64 = AtomicU64::new(0);

fn repo_plugin(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../plugins/{name}"))
}

fn temp_project(label: &str) -> PathBuf {
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "gd-mcp-plugins-{label}-{}-{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("fixtures")).unwrap();
    fs::create_dir_all(dir.join("assets")).unwrap();
    fs::copy(
        repo_plugin("jianying").join("fixtures/sample_draft.json"),
        dir.join("fixtures/sample_draft.json"),
    )
    .unwrap();
    fs::copy(
        repo_plugin("excel").join("fixtures/sample.csv"),
        dir.join("fixtures/sample.csv"),
    )
    .unwrap();
    fs::write(dir.join("assets/bgm.wav"), b"RIFF-not-decoded").unwrap();
    dir
}

fn runtime(project: &PathBuf) -> Arc<PluginRuntime> {
    let mut registry = PluginRegistry::new();
    registry.load_from_dir(&repo_plugin("jianying")).unwrap();
    registry.load_from_dir(&repo_plugin("excel")).unwrap();
    let executor = CompositeExecutor::new(vec![
        Box::new(JianyingExecutor::new(project).unwrap()),
        Box::new(ExcelExecutor::new(project).unwrap()),
    ]);
    Arc::new(PluginRuntime::from_executor(registry, executor))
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
fn plugin_actions_are_discoverable_guideable_and_executable_via_mcp_handler() {
    let project = temp_project("discover");
    let handler = CoreToolHandler::new()
        .with_plugin_runtime(runtime(&project))
        .with_mode(Mode::Background);

    // Discovery: apps/catalog version, search, guide lookup.
    let apps = call(&handler, "list_apps", json!({}));
    assert!(!apps.is_error);
    let apps_body = apps.structured_content.as_ref().unwrap();
    assert!(apps_body["apps"]
        .as_array()
        .unwrap()
        .iter()
        .any(|app| app == "plugins"));
    assert_eq!(apps_body["catalog_version"], CATALOG_VERSION);

    let search = call(
        &handler,
        "search_actions",
        json!({"query": "jianying draft"}),
    );
    assert!(!search.is_error);
    let search_body = search.structured_content.as_ref().unwrap();
    assert_eq!(search_body["catalog_version"], CATALOG_VERSION);
    let matches = search_body["actions"].as_array().unwrap();
    assert!(matches
        .iter()
        .any(|action| action["id"] == "jianying.draft.create"));
    assert!(matches
        .iter()
        .all(|action| action["app"] == "plugins" && action["version"] == 2));
    assert!(matches.iter().any(|action| action["plugin"] == "jianying"));

    let guide = call(
        &handler,
        "get_action_guide",
        json!({"action_id": "jianying.draft.create"}),
    );
    assert!(!guide.is_error);
    assert!(guide.content.contains("dry_run"));
    assert!(guide.content.contains("confirm"));
    let guide_body = guide.structured_content.as_ref().unwrap();
    assert_eq!(guide_body["catalog_version"], CATALOG_VERSION);
    assert_eq!(guide_body["action"]["plugin"], "jianying");
    assert_eq!(guide_body["action"]["version"], 2);
    assert_eq!(guide_body["action"]["mutating"], true);

    let xlsx_guide = call(
        &handler,
        "get_action_guide",
        json!({"action_id": "excel.xlsx.write"}),
    );
    assert!(xlsx_guide.content.contains("NOT SUPPORTED"));
    assert!(xlsx_guide.content.contains("plugin_unsupported"));

    // Core meta action lists plugin actions without any backend.
    let listed = call(
        &handler,
        "execute_action",
        json!({"action_id": "plugins.list"}),
    );
    assert!(!listed.is_error);
    let listed_body = listed.structured_content.as_ref().unwrap();
    assert_eq!(listed_body["count"], 11);
    assert_eq!(listed_body["catalog_version"], CATALOG_VERSION);
    assert!(listed_body["actions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|action| action["id"] == "excel.csv.read"));

    // Control-plane /guides projection carries version and plugin metadata.
    let guides = gd_mcp::guides_from_catalog(handler.catalog());
    let jianying = guides
        .iter()
        .find(|guide| guide["id"] == "jianying.draft.create")
        .unwrap();
    assert_eq!(jianying["version"], 2);
    assert_eq!(jianying["plugin"], "jianying");

    // Mutating plugin action: default dry-run writes nothing.
    let dry = call(
        &handler,
        "execute_action",
        json!({"action_id": "jianying.draft.create", "input": {"name": "clip"}}),
    );
    assert!(!dry.is_error);
    assert_eq!(
        dry.structured_content.as_ref().unwrap()["dry_run"],
        json!(true)
    );
    assert!(!project.join("drafts/clip/draft_content.json").exists());

    // Missing confirmation is refused and still writes nothing.
    let refused = call(
        &handler,
        "execute_action",
        json!({"action_id": "jianying.draft.create", "input": {"name": "clip", "dry_run": false}}),
    );
    assert_eq!(error_code(&refused), "confirmation_required");
    assert!(!project.join("drafts/clip/draft_content.json").exists());

    // Confirmed mutation succeeds and subsequent actions work.
    let created = call(
        &handler,
        "execute_action",
        json!({
            "action_id": "jianying.draft.create",
            "input": {"name": "clip", "dry_run": false, "confirm": true}
        }),
    );
    assert!(!created.is_error);
    assert_eq!(
        created.structured_content.as_ref().unwrap()["dry_run"],
        false
    );
    assert!(project.join("drafts/clip/draft_content.json").is_file());

    let text = call(
        &handler,
        "execute_action",
        json!({
            "action_id": "jianying.text.add",
            "input": {"name": "clip", "text": "标题", "dry_run": false, "confirm": true}
        }),
    );
    assert!(!text.is_error);
    assert_eq!(
        text.structured_content.as_ref().unwrap()["material_count"],
        1
    );

    let audio = call(
        &handler,
        "execute_action",
        json!({
            "action_id": "jianying.audio.add",
            "input": {"name": "clip", "asset": "assets/bgm.wav", "dry_run": false, "confirm": true}
        }),
    );
    assert!(!audio.is_error);

    let export = call(
        &handler,
        "execute_action",
        json!({
            "action_id": "jianying.draft.export",
            "input": {"name": "clip", "dry_run": false, "confirm": true}
        }),
    );
    assert!(!export.is_error);
    assert!(project.join("exports/clip/draft_summary.json").is_file());

    // Excel CSV read + honest xlsx refusal.
    let csv = call(
        &handler,
        "execute_action",
        json!({"action_id": "excel.csv.read", "input": {"path": "fixtures/sample.csv"}}),
    );
    assert!(!csv.is_error);
    assert_eq!(csv.structured_content.as_ref().unwrap()["row_count"], 3);

    let xlsx = call(
        &handler,
        "execute_action",
        json!({
            "action_id": "excel.xlsx.write",
            "input": {"path": "out/book.xlsx", "rows": [["a"]], "dry_run": false, "confirm": true}
        }),
    );
    assert_eq!(error_code(&xlsx), "plugin_unsupported");
    assert!(!project.join("out/book.xlsx").exists());

    let _ = fs::remove_dir_all(&project);
}

#[test]
fn plugin_actions_are_capability_gated_and_mode_blocked() {
    let project = temp_project("gated");
    let mut registry = PluginRegistry::new();
    registry.load_from_dir(&repo_plugin("jianying")).unwrap();
    let mut catalog = default_catalog();
    assert_eq!(catalog.register_plugins(&registry), 7);

    // Discoverable plugin actions without a runtime binding are refused.
    let no_runtime = CoreToolHandler::new().with_catalog(catalog);
    let missing = call(
        &no_runtime,
        "execute_action",
        json!({"action_id": "jianying.draft.create", "input": {"name": "x"}}),
    );
    assert_eq!(error_code(&missing), "capability_unavailable");
    assert!(!project.join("drafts/x").exists());

    let runtime = runtime(&project);

    // Guide mode blocks mutating plugin actions (dry-run included).
    let guide = CoreToolHandler::new()
        .with_plugin_runtime(runtime.clone())
        .with_mode(Mode::Guide);
    let blocked = call(
        &guide,
        "execute_action",
        json!({"action_id": "jianying.draft.create", "input": {"name": "x"}}),
    );
    assert_eq!(error_code(&blocked), "blocked_guide");
    assert!(!project.join("drafts/x").exists());

    // Read-only handler blocks mutating plugin actions.
    let readonly = CoreToolHandler::new()
        .with_plugin_runtime(runtime.clone())
        .with_readonly(true);
    let blocked = call(
        &readonly,
        "execute_action",
        json!({"action_id": "jianying.draft.create", "input": {"name": "x", "dry_run": false, "confirm": true}}),
    );
    assert_eq!(error_code(&blocked), "blocked_readonly");
    assert!(!project.join("drafts/x").exists());

    // Global dry-run mode cannot be overridden with dry_run=false.
    let dry_run = CoreToolHandler::new()
        .with_plugin_runtime(runtime)
        .with_mode(Mode::DryRun);
    let blocked = call(
        &dry_run,
        "execute_action",
        json!({
            "action_id": "jianying.draft.create",
            "input": {"name": "x", "dry_run": false, "confirm": true}
        }),
    );
    assert_eq!(error_code(&blocked), "blocked_dry_run");
    assert!(!project.join("drafts/x").exists());

    let planned = call(
        &dry_run,
        "execute_action",
        json!({"action_id": "jianying.draft.create", "input": {"name": "x"}}),
    );
    assert!(!planned.is_error);
    assert_eq!(
        planned.structured_content.as_ref().unwrap()["dry_run"],
        json!(true)
    );
    assert!(!project.join("drafts/x").exists());

    let unknown = call(
        &dry_run,
        "execute_action",
        json!({"action_id": "jianying.missing", "input": {}}),
    );
    assert_eq!(error_code(&unknown), "action_not_found");

    let _ = fs::remove_dir_all(&project);
}
