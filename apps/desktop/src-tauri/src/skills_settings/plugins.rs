//! Read-only plugin manifest scan for the Skills settings panel. Uses the
//! shared gd-plugin symlink-safe scanner and reports invalid entries explicitly.

use std::fs;
use std::path::Path;

use gd_plugin::scan_plugins_dir;

use super::{PluginActionView, PluginPermissionsView, PluginRowView, PluginsView};

pub fn scan_plugins(root: Option<&Path>) -> PluginsView {
    let Some(root) = root else {
        return PluginsView {
            dir: String::new(),
            exists: false,
            state: "unavailable".into(),
            plugins: Vec::new(),
            error: Some("config directory unavailable".into()),
        };
    };
    let display = root.display().to_string();
    let meta = match fs::symlink_metadata(root) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return PluginsView {
                dir: display,
                exists: false,
                state: "missing".into(),
                plugins: Vec::new(),
                error: None,
            };
        }
        Err(error) => {
            return PluginsView {
                dir: display,
                exists: true,
                state: "invalid".into(),
                plugins: Vec::new(),
                error: Some(format!("plugins directory unreadable: {error}")),
            };
        }
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return PluginsView {
            dir: display,
            exists: true,
            state: "invalid".into(),
            plugins: Vec::new(),
            error: Some(
                "plugins directory must be a real directory (symlinks are not followed)".into(),
            ),
        };
    }
    match scan_plugins_dir(root) {
        Ok(scanned) => {
            let plugins = scanned
                .into_iter()
                .map(|entry| {
                    let dir_name = entry
                        .dir
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("<non-utf8>")
                        .to_string();
                    match entry.result {
                        Ok(manifest) => PluginRowView {
                            dir_name,
                            valid: true,
                            id: Some(manifest.id),
                            name: Some(manifest.name),
                            version: Some(manifest.version),
                            license: Some(manifest.license),
                            source: Some(manifest.source),
                            catalog_version: Some(manifest.catalog_version),
                            actions: manifest
                                .actions
                                .into_iter()
                                .map(|action| PluginActionView {
                                    id: action.id,
                                    summary: action.summary,
                                    mutating: action.mutating,
                                })
                                .collect(),
                            permissions: Some(PluginPermissionsView {
                                apps: manifest.permissions.apps,
                                needs_foreground: manifest.permissions.needs_foreground,
                                writes_files: manifest.permissions.writes_files,
                                network: manifest.permissions.network,
                            }),
                            error: None,
                            error_code: None,
                        },
                        Err(error) => PluginRowView {
                            dir_name,
                            valid: false,
                            id: None,
                            name: None,
                            version: None,
                            license: None,
                            source: None,
                            catalog_version: None,
                            actions: Vec::new(),
                            permissions: None,
                            error: Some(error.message().to_string()),
                            error_code: Some(error.code().to_string()),
                        },
                    }
                })
                .collect();
            PluginsView {
                dir: display,
                exists: true,
                state: "ok".into(),
                plugins,
                error: None,
            }
        }
        Err(error) => PluginsView {
            dir: display,
            exists: true,
            state: "invalid".into(),
            plugins: Vec::new(),
            error: Some(error.message().to_string()),
        },
    }
}
