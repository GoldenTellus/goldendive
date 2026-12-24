//! Plugin SDK: manifest, validation and registry (ADR-0004; 1.0 ships SDK + sample plugin).
#![forbid(unsafe_code)]

pub mod manifest;
pub mod registry;

pub use manifest::{Manifest, PluginAction, PluginError, PluginPermissions, API_VERSION};
pub use registry::PluginRegistry;
