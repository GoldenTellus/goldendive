use std::path::PathBuf;

use gd_discovery::{default_catalog, CATALOG_VERSION};
use gd_plugin::PluginRegistry;

fn plugin_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../plugins/{name}"))
}

#[test]
fn jianying_and_excel_packages_load_into_versioned_catalog() {
    let mut registry = PluginRegistry::new();
    let jianying = registry.load_from_dir(&plugin_dir("jianying")).unwrap();
    assert_eq!(jianying.id, "jianying");
    assert_eq!(jianying.catalog_version, 2);
    assert_eq!(jianying.actions.len(), 7);
    assert!(jianying.permissions.writes_files);
    assert!(!jianying.permissions.network);
    assert!(!jianying.permissions.needs_foreground);

    let excel = registry.load_from_dir(&plugin_dir("excel")).unwrap();
    assert_eq!(excel.id, "excel");
    assert_eq!(excel.catalog_version, 2);
    assert_eq!(excel.actions.len(), 4);

    let mut catalog = default_catalog();
    let before = catalog.entries().len();
    assert_eq!(catalog.register_plugins(&registry), 11);
    assert_eq!(catalog.entries().len(), before + 11);
    assert!(catalog.apps().contains(&"plugins"));

    let create = catalog.guide("jianying.draft.create").unwrap();
    assert_eq!(create.app, "plugins");
    assert_eq!(create.version, 2);
    assert_eq!(create.plugin.as_deref(), Some("jianying"));
    assert!(create.mutating);
    assert!(create.guide.contains("dry_run"));
    assert!(create.guide.contains("confirm"));

    let inspect = catalog.guide("jianying.draft.inspect").unwrap();
    assert!(!inspect.mutating);

    let csv_read = catalog.guide("excel.csv.read").unwrap();
    assert_eq!(csv_read.plugin.as_deref(), Some("excel"));
    assert!(!csv_read.mutating);
    assert!(csv_read.guide.contains(".csv"));

    let xlsx = catalog.guide("excel.xlsx.read").unwrap();
    assert_eq!(xlsx.plugin.as_deref(), Some("excel"));
    assert!(!xlsx.mutating);
    assert!(xlsx.guide.contains(".xlsx"));
    assert!(xlsx.guide.contains("never evaluated"));
    assert!(!xlsx.guide.contains("NOT SUPPORTED"));
    let xlsx_write = catalog.guide("excel.xlsx.write").unwrap();
    assert!(xlsx_write.mutating);
    assert!(xlsx_write.guide.contains("literal"));
    assert!(xlsx_write.guide.contains("dry_run"));

    // Guide lookup returns the entry and current catalog version.
    let (entry, version) = catalog.guide_with_version("jianying.draft.create").unwrap();
    assert_eq!(entry.id, "jianying.draft.create");
    assert_eq!(version, CATALOG_VERSION);

    // Search by plugin id, guide terms and action id.
    assert_eq!(catalog.plugin_actions("jianying").len(), 7);
    assert_eq!(catalog.plugin_actions("excel").len(), 4);
    assert!(catalog.search("jianying draft").len() >= 5);
    assert!(catalog
        .search("transition fade")
        .iter()
        .any(|entry| entry.id == "jianying.transition.add"));
    assert!(catalog
        .search("xlsx workbook")
        .iter()
        .any(|entry| entry.id == "excel.xlsx.read"));
    assert!(catalog
        .search("csv tsv")
        .iter()
        .any(|e| e.id == "excel.csv.read"));

    // Plugin actions remain out of default_catalog until registered.
    let core = default_catalog();
    assert!(core.guide("jianying.draft.create").is_none());
    assert!(core.guide("excel.csv.read").is_none());
    assert!(core.guide("plugins.list").is_some());
    assert_eq!(core.guide("plugins.list").unwrap().version, 2);
}

#[test]
fn plugin_registration_is_idempotent_and_does_not_override_core() {
    let mut registry = PluginRegistry::new();
    registry.load_from_dir(&plugin_dir("excel")).unwrap();
    let mut catalog = default_catalog();
    let before = catalog.entries().len();
    assert_eq!(catalog.register_plugins(&registry), 4);
    assert_eq!(catalog.register_plugins(&registry), 0);
    assert_eq!(catalog.entries().len(), before + 4);
    assert_eq!(
        catalog.guide("core.files").unwrap().summary,
        "List, rename or read PDF files in home"
    );
}
