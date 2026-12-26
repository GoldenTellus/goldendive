//! Plugin SDK: manifest, validation, safe loader, registry and vertical executors
//! (ADR-0004; 1.0 ships SDK + sample/vertical plugin packages).
#![forbid(unsafe_code)]

pub mod loader;
pub mod manifest;
pub mod registry;
pub mod runtime;
pub mod safe_fs;
pub mod verticals;

pub use loader::{
    load_manifest_dir, scan_plugins_dir, ScannedPlugin, MAX_MANIFEST_BYTES, MAX_PLUGIN_DIRS,
};
pub use manifest::{
    Manifest, PluginAction, PluginError, PluginPermissions, API_VERSION, DEFAULT_CATALOG_VERSION,
};
pub use registry::PluginRegistry;
pub use runtime::{PluginExecutor, PluginHost, PluginRuntime};
pub use safe_fs::{validate_relative_path, SafeRoot};
pub use verticals::{CompositeExecutor, ExcelExecutor, JianyingExecutor, SampleExecutor};
