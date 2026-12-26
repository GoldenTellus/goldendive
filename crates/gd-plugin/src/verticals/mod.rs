//! Host-side executors for vertical plugin packages (Jianying draft, Excel CSV/TSV).
//!
//! Plugin packages contain manifests, guides, fixtures and documentation only;
//! executable behavior lives here behind the same `PluginExecutor` trait so the
//! host retains path/symlink/size/confirmation controls.
use serde_json::Value;

use crate::manifest::{PluginAction, PluginError};

mod common;
pub mod excel;
pub mod jianying;

pub use excel::ExcelExecutor;
pub use jianying::JianyingExecutor;

/// Reference executor for the sample-minimal plugin actions (no files/network).
pub struct SampleExecutor;

impl crate::runtime::PluginExecutor for SampleExecutor {
    fn execute(&self, action: &PluginAction, args: &Value) -> Result<Value, PluginError> {
        let text = args.get("text").and_then(Value::as_str).unwrap_or("");
        match action.id.as_str() {
            "sample.echo" => Ok(serde_json::json!({"action": action.id, "echo": text})),
            "sample.note" => {
                Ok(serde_json::json!({"action": action.id, "note": text, "written": false}))
            }
            other => Err(PluginError::Unsupported(format!(
                "unsupported sample action {other}"
            ))),
        }
    }
}

/// Dispatch an action to the first executor that recognizes it. Executors use
/// [`PluginError::Unsupported`] for foreign/unavailable actions so composition
/// only stops on real errors.
pub struct CompositeExecutor {
    executors: Vec<Box<dyn crate::runtime::PluginExecutor>>,
}

impl CompositeExecutor {
    pub fn new(executors: Vec<Box<dyn crate::runtime::PluginExecutor>>) -> Self {
        Self { executors }
    }
}

impl crate::runtime::PluginExecutor for CompositeExecutor {
    fn execute(&self, action: &PluginAction, args: &Value) -> Result<Value, PluginError> {
        let mut unsupported = None;
        for executor in &self.executors {
            match executor.execute(action, args) {
                Err(PluginError::Unsupported(message)) => {
                    if unsupported.is_none() {
                        unsupported = Some(message);
                    }
                }
                other => return other,
            }
        }
        Err(PluginError::Unsupported(unsupported.unwrap_or_else(|| {
            format!("unsupported plugin action {}", action.id)
        })))
    }
}

#[cfg(test)]
mod sample_tests {
    use super::*;
    use crate::manifest::{Manifest, PluginAction, PluginPermissions, API_VERSION};
    use crate::runtime::PluginExecutor;

    fn action(id: &str) -> PluginAction {
        PluginAction {
            id: id.into(),
            summary: "s".into(),
            guide: "g".into(),
            mutating: false,
        }
    }

    #[test]
    fn sample_executor_echoes_and_rejects_foreign_actions() {
        let executor = SampleExecutor;
        let out = executor
            .execute(&action("sample.echo"), &serde_json::json!({"text": "hi"}))
            .unwrap();
        assert_eq!(out["echo"], "hi");
        let out = executor
            .execute(&action("sample.note"), &serde_json::json!({"text": "todo"}))
            .unwrap();
        assert_eq!(out["note"], "todo");
        assert_eq!(out["written"], false);
        assert!(matches!(
            executor.execute(&action("excel.csv.read"), &serde_json::json!({})),
            Err(PluginError::Unsupported(_))
        ));
        let manifest = Manifest {
            id: "sample.minimal".into(),
            name: "Sample".into(),
            version: "0.1.0".into(),
            api_version: API_VERSION,
            min_goldendive: "1.0.0".into(),
            license: "MIT".into(),
            source: "original".into(),
            catalog_version: crate::manifest::DEFAULT_CATALOG_VERSION,
            actions: vec![action("sample.echo")],
            permissions: PluginPermissions::default(),
        };
        assert_eq!(manifest.actions.len(), 1);
    }
}
