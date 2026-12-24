use serde_json::Value;

use crate::manifest::{PluginAction, PluginError};
use crate::registry::PluginRegistry;

/// Host-side binding that executes a plugin action after the host has validated
/// the manifest and permissions. Plugins carry no native code in 1.0.
pub trait PluginExecutor: Send + Sync {
    fn execute(&self, action: &PluginAction, args: &Value) -> Result<Value, PluginError>;
}

/// Host combining a loaded plugin registry with a local executor binding.
pub struct PluginHost<'a> {
    registry: &'a PluginRegistry,
    executor: &'a dyn PluginExecutor,
}

impl<'a> PluginHost<'a> {
    pub fn new(registry: &'a PluginRegistry, executor: &'a dyn PluginExecutor) -> Self {
        Self { registry, executor }
    }

    pub fn find_action(&self, action_id: &str) -> Option<&PluginAction> {
        self.registry.find_action(action_id)
    }

    /// Execute an action by id; args must be a JSON object or null.
    pub fn execute(&self, action_id: &str, args: &Value) -> Result<Value, PluginError> {
        let action = self
            .registry
            .find_action(action_id)
            .ok_or_else(|| PluginError::Invalid(format!("unknown plugin action {action_id}")))?;
        if !(args.is_object() || args.is_null()) {
            return Err(PluginError::Invalid(
                "plugin action args must be an object or null".into(),
            ));
        }
        self.executor.execute(action, args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{Manifest, PluginPermissions, API_VERSION};

    fn registry() -> PluginRegistry {
        let m = Manifest {
            id: "sample.minimal".into(),
            name: "Sample".into(),
            version: "0.1.0".into(),
            api_version: API_VERSION,
            min_goldendive: "1.0.0".into(),
            license: "MIT".into(),
            source: "original".into(),
            actions: vec![PluginAction {
                id: "sample.echo".into(),
                summary: "Echo".into(),
                guide: "Pass text".into(),
                mutating: false,
            }],
            permissions: PluginPermissions::default(),
        };
        let mut r = PluginRegistry::new();
        r.load_from_json(&serde_json::to_string(&m).unwrap())
            .unwrap();
        r
    }

    struct Echo;
    impl PluginExecutor for Echo {
        fn execute(&self, action: &PluginAction, args: &Value) -> Result<Value, PluginError> {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            Ok(serde_json::json!({"action": action.id, "echo": text}))
        }
    }

    #[test]
    fn host_executes_known_action_and_validates_args() {
        let r = registry();
        let host = PluginHost::new(&r, &Echo);
        let out = host
            .execute("sample.echo", &serde_json::json!({"text": "hi"}))
            .unwrap();
        assert_eq!(out["echo"], "hi");
        assert_eq!(out["action"], "sample.echo");
        assert!(host
            .execute("sample.missing", &serde_json::json!({}))
            .is_err());
        assert!(host
            .execute("sample.echo", &serde_json::json!([1, 2]))
            .is_err());
    }
}
