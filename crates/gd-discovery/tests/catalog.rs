use gd_discovery::{default_catalog, ActionSpec};
use gd_plugin::{PluginRegistry, API_VERSION};

fn spec(id: &str, app: &str, summary: &str, guide: &str, mutating: bool) -> ActionSpec {
    ActionSpec {
        id: id.into(),
        app: app.into(),
        summary: summary.into(),
        guide: guide.into(),
        mutating,
    }
}

#[test]
fn core_catalog_has_core_canvas_desk_point_providers() {
    let c = default_catalog();
    assert!(c.entries().len() >= 17);
    assert!(c.apps().contains(&"canvas"));
    assert!(c.apps().contains(&"desk"));
    assert!(c.guide("core.files").is_some());
    assert!(c.guide("missing").is_none());
    assert!(!c.search("canvas").is_empty());
    let all = c.search("");
    assert_eq!(all.len(), c.entries().len());
}
#[test]
fn registers_plugin_actions_without_overwriting_core() {
    let manifest = serde_json::json!({
        "id": "sample.excel", "name": "Excel", "version": "0.1.0",
        "api_version": API_VERSION, "min_goldendive": "1.0.0",
        "license": "MIT", "source": "original",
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
    assert_eq!(excel.app, "plugin");
    assert!(excel.mutating);
    assert_eq!(
        c.guide("core.files").unwrap().summary,
        "List, rename or read PDF files in home"
    );
    assert!(c.apps().contains(&"plugin"));
    assert!(c.search("excel").iter().any(|e| e.id == "excel.write"));
}

#[test]
fn register_dedupes_by_id() {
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
}
