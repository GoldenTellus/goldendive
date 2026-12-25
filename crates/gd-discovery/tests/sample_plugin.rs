use std::path::PathBuf;

use gd_discovery::{default_catalog, CATALOG_VERSION};
use gd_plugin::PluginRegistry;

#[test]
fn sample_plugin_actions_are_registered_in_catalog() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/sample-minimal");
    let mut registry = PluginRegistry::new();
    registry.load_from_dir(&dir).unwrap();
    let mut catalog = default_catalog();
    let before = catalog.entries().len();
    assert_eq!(catalog.register_plugins(&registry), 2);
    assert_eq!(catalog.entries().len(), before + 2);
    assert_eq!(catalog.guide("sample.echo").unwrap().app, "plugins");
    assert_eq!(catalog.guide("sample.echo").unwrap().version, 1);
    assert_eq!(
        catalog.guide("sample.echo").unwrap().plugin.as_deref(),
        Some("sample.minimal")
    );
    assert!(!catalog.guide("sample.echo").unwrap().mutating);
    assert!(catalog.search("sample").len() >= 2);
    assert_eq!(catalog.plugin_actions("sample.minimal").len(), 2);
    assert_eq!(CATALOG_VERSION, 2);
}
