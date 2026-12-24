//! Action discovery catalog (progressive: list apps -> search -> guide -> execute).
#![forbid(unsafe_code)]

pub mod catalog;

pub use catalog::{default_catalog, ActionCatalog, ActionSpec, CATALOG_VERSION};
