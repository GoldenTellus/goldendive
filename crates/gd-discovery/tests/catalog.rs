use gd_discovery::{default_catalog, ActionCatalog, ActionSpec, CATALOG_VERSION};
use gd_plugin::{PluginRegistry, API_VERSION};

fn spec(id: &str, app: &str, summary: &str, guide: &str, mutating: bool) -> ActionSpec {
    ActionSpec {
        id: id.into(),
        app: app.into(),
        summary: summary.into(),
        guide: guide.into(),
        mutating,
        version: 1,
        plugin: None,
    }
}

#[test]
fn core_catalog_has_core_canvas_desk_point_providers_plugins() {
    let c = default_catalog();
    assert_eq!(CATALOG_VERSION, 2);
    assert_eq!(c.version(), CATALOG_VERSION);
    assert!(c.entries().len() >= 18);
    for app in ["canvas", "desk", "point", "providers", "plugins"] {
        assert!(c.apps().contains(&app), "missing app {app}");
    }
    assert!(c.guide("core.files").is_some());
    assert!(c.guide("plugins.list").is_some());
    assert!(c.guide("missing").is_none());
    assert!(!c.search("canvas").is_empty());
    assert_eq!(c.search("plugins").len(), 1);
    let all = c.search("");
    assert_eq!(all.len(), c.entries().len());

    // Vertical plugin actions must never be baked into the core catalog (N-07).
    assert!(c.guide("jianying.draft.create").is_none());
    assert!(c.guide("excel.csv.write").is_none());

    // Versioned entries: original core entries are v1, plugin-aware entry is v2.
    assert_eq!(c.guide("core.files").unwrap().version, 1);
    let plugins_list = c.guide("plugins.list").unwrap();
    assert_eq!(plugins_list.version, 2);
    assert_eq!(plugins_list.app, "plugins");
    assert_eq!(
        c.guide_with_version("core.files").unwrap().1,
        CATALOG_VERSION
    );
}

#[test]
fn registers_plugin_actions_without_overwriting_core() {
    let manifest = serde_json::json!({
        "id": "sample.excel", "name": "Excel", "version": "0.1.0",
        "api_version": API_VERSION, "min_goldendive": "1.0.0",
        "license": "MIT", "source": "original", "catalog_version": 2,
        "actions": [
            {"id": "excel.write", "summary": "Write cells", "guide": "cells", "mutating": true},
            {"id": "core.files", "summary": "dup", "guide": "dup", "mutating": true}
        ]
    })
    .to_string();
    let mut registry = PluginRegistry::new();
    registry.load_from_json(&manifest).unwrap();
    let mut c = default_catalog();
    let before = c.entries().len();
    let added = c.register_plugins(&registry);
    assert_eq!(added, 1);
    assert_eq!(c.entries().len(), before + 1);
    let excel = c.guide("excel.write").unwrap();
    assert_eq!(excel.app, "plugins");
    assert_eq!(excel.plugin.as_deref(), Some("sample.excel"));
    assert_eq!(excel.version, 2);
    assert!(excel.mutating);
    assert_eq!(c.plugin_actions("sample.excel").len(), 1);
    assert_eq!(
        c.guide("core.files").unwrap().summary,
        "List, rename or read PDF files in home"
    );
    assert!(c.apps().contains(&"plugins"));
    assert!(c.search("excel").iter().any(|e| e.id == "excel.write"));
    assert!(c
        .search("write cells")
        .iter()
        .any(|e| e.id == "excel.write"));
}

#[test]
fn register_dedupes_by_id_and_filters_unsupported_versions() {
    let mut c = default_catalog();
    let before = c.entries().len();
    c.register([spec("core.files", "files", "duplicate", "dup", true)]);
    assert_eq!(c.entries().len(), before);
    c.register([spec(
        "plugin.excel.write",
        "excel",
        "Write cells",
        "cells",
        true,
    )]);
    assert_eq!(c.entries().len(), before + 1);

    let mut future = spec("future.entry", "plugins", "future", "future", false);
    future.version = CATALOG_VERSION + 1;
    let mut invalid = spec("invalid.entry", "plugins", "zero", "zero", false);
    invalid.version = 0;
    c.register([future, invalid]);
    assert!(c.guide("future.entry").is_none());
    assert!(c.guide("invalid.entry").is_none());
}

#[test]
fn search_supports_tokens_guides_and_plugin_ids() {
    let c = default_catalog();
    assert_eq!(c.search("appearance").len(), 1);
    assert_eq!(
        c.search("largest solid-color").first().unwrap().id,
        "canvas.detect"
    );
    assert!(c
        .search("mode dark toggle")
        .iter()
        .any(|e| e.id == "core.appearance"));
    assert!(c.search("no such action").is_empty());

    let mut with_plugin = ActionCatalog::new(vec![]);
    let mut action = spec(
        "jianying.draft.create",
        "plugins",
        "Create draft",
        "dry_run false confirm true",
        true,
    );
    action.version = 2;
    action.plugin = Some("jianying".into());
    with_plugin.register([action]);
    assert_eq!(with_plugin.search("jianying draft").len(), 1);
    assert_eq!(with_plugin.search("confirm dry_run").len(), 1);
    assert_eq!(with_plugin.search("jianying confirm").len(), 1);
    assert_eq!(with_plugin.plugin_actions("jianying").len(), 1);
}

#[test]
fn core_entries_cover_f04_actions_and_readback_metadata() {
    let c = default_catalog();
    let core: Vec<_> = c
        .entries()
        .iter()
        .filter(|entry| entry.id.starts_with("core."))
        .collect();
    assert_eq!(core.len(), 10);
    let expectations: [(&str, &[&str]); 10] = [
        (
            "core.appearance",
            &["mode", "dark", "light", "toggle", "readback"],
        ),
        (
            "core.files",
            &[
                "list",
                "rename",
                "read_pdf",
                "renames",
                ".ssh",
                ".gnupg",
                ".aws",
                ".kube",
                ".config",
                "keychains",
                "readback",
            ],
        ),
        (
            "core.reminders",
            &[
                "add", "list", "complete", "title", "due_date", "due_time", "notes", "readback",
            ],
        ),
        (
            "core.shortcuts",
            &[
                "create",
                "list",
                "run",
                "sign",
                "show_result",
                "show_alert",
                "show_notification",
                "speak_text",
                "open_url",
                "readback",
            ],
        ),
        (
            "core.numbers",
            &["create_table", "read_table", "rows", "readback"],
        ),
        (
            "core.pages",
            &[
                "write_document",
                "text",
                "save_path",
                "open_with",
                "readback",
            ],
        ),
        (
            "core.textedit",
            &[
                "write_document",
                "text",
                "save_path",
                "open_with",
                "readback",
            ],
        ),
        (
            "core.quicktime",
            &[
                "info",
                "seek",
                "sample_frames",
                "find_color",
                "start",
                "end",
                "count",
                "readback",
            ],
        ),
        (
            "core.keynote",
            &["update_chart", "chart_type", "legend", "readback"],
        ),
        ("core.hand_to_user", &["pause", "continue", "reason", "app"]),
    ];
    for (id, terms) in expectations {
        let guide = c
            .guide(id)
            .unwrap_or_else(|| panic!("missing {id}"))
            .guide
            .to_ascii_lowercase();
        for term in terms {
            assert!(guide.contains(term), "{id} guide missing '{term}': {guide}");
        }
    }
    assert!(c.guide("core.sh").is_none());
    assert!(c.guide("core.files.rename_all").is_none());
}
