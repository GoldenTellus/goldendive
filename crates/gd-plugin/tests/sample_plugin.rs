use std::path::PathBuf;

use gd_plugin::{PluginAction, PluginError, PluginExecutor, PluginHost, PluginRegistry};
use serde_json::{json, Value};

fn sample_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/sample-minimal")
}

struct SampleExecutor;
impl PluginExecutor for SampleExecutor {
    fn execute(&self, action: &PluginAction, args: &Value) -> Result<Value, PluginError> {
        let text = args.get("text").and_then(Value::as_str).unwrap_or("");
        match action.id.as_str() {
            "sample.echo" => Ok(json!({"echo": text})),
            "sample.note" => Ok(json!({"note": text, "written": false})),
            _ => Err(PluginError::Invalid("unsupported sample action".into())),
        }
    }
}

#[test]
fn sample_package_loads_validates_and_executes_through_host() {
    let mut registry = PluginRegistry::new();
    let manifest = registry.load_from_dir(&sample_dir()).unwrap();
    assert_eq!(manifest.id, "sample.minimal");
    assert_eq!(manifest.license, "MIT");
    assert_eq!(manifest.actions.len(), 2);
    assert!(!manifest.permissions.writes_files);
    assert!(!manifest.permissions.network);
    assert!(manifest.permissions.apps.is_empty());

    let host = PluginHost::new(&registry, &SampleExecutor);
    assert!(!host.find_action("sample.echo").unwrap().mutating);
    assert_eq!(
        host.execute("sample.echo", &json!({"text": "hello"}))
            .unwrap(),
        json!({"echo": "hello"})
    );
    assert_eq!(
        host.execute("sample.note", &json!({"text": "todo"}))
            .unwrap(),
        json!({"note": "todo", "written": false})
    );
    assert!(host.execute("sample.missing", &json!({})).is_err());
    assert!(host
        .execute("sample.echo", &json!("not-an-object"))
        .is_err());
    assert!(registry.load_from_dir(&sample_dir()).is_err());
}
