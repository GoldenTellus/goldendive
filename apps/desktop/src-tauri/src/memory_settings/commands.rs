//! Tauri command surface for fastbrain memory diagnostics/GC/clear.

use std::sync::Arc;

use tauri::State;

use super::{MemoryActionView, MemorySettingsError, MemorySettingsService, MemorySettingsView};

/// Tauri command: read fastbrain DB path, stats and TTL/quota policy (no hidden creation).
#[tauri::command]
pub fn memory_settings_get(service: State<'_, Arc<MemorySettingsService>>) -> MemorySettingsView {
    service.view()
}

/// Tauri command: run explicit GC (TTL + quota) and return the refreshed stats/report.
#[tauri::command]
pub fn memory_settings_gc(
    service: State<'_, Arc<MemorySettingsService>>,
) -> Result<MemoryActionView, MemorySettingsError> {
    service.gc()
}

/// Tauri command: clear all four fastbrain tables; requires explicit `confirm: true`.
#[tauri::command]
pub fn memory_settings_clear(
    service: State<'_, Arc<MemorySettingsService>>,
    confirm: bool,
) -> Result<MemoryActionView, MemorySettingsError> {
    service.clear(confirm)
}
