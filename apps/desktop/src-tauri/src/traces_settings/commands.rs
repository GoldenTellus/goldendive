//! Tauri command surface for read-only local trace diagnostics.

use std::sync::Arc;

use tauri::State;

use super::{TraceSettingsService, TraceSettingsView};

/// Tauri command: read bounded local trace metadata and newest redacted events.
#[tauri::command]
pub fn traces_settings_get(
    service: State<'_, Arc<TraceSettingsService>>,
    limit: Option<u32>,
) -> TraceSettingsView {
    service.view(limit)
}
