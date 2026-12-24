//! Plugin SDK: manifest, validation and registry (ADR-0004; 1.0 ships SDK + sample plugin).
#![forbid(unsafe_code)]

pub mod loader;
pub mod manifest;
pub mod registry;
pub mod runtime;

pub use loader::{
    load_manifest_dir, scan_plugins_dir, ScannedPlugin, MAX_MANIFEST_BYTES, MAX_PLUGIN_DIRS,
};
pub use manifest::{Manifest, PluginAction, PluginError, PluginPermissions, API_VERSION};
pub use registry::PluginRegistry;
pub use runtime::{PluginExecutor, PluginHost};
