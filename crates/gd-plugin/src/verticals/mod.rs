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
