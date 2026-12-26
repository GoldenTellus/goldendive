//! Tauri command surface for browser control policy settings (App source only).

use std::sync::Arc;

use serde_json::Value;
use tauri::State;

use super::{BrowserSettingsError, BrowserSettingsService};

/// Tauri command: read `/browsers` status view (per-browser switches, first-use
/// acknowledgement, MCP browser grant, fail-closed config error).
#[tauri::command]
pub fn browser_settings_get(
    service: State<'_, Arc<BrowserSettingsService>>,
) -> Result<Value, BrowserSettingsError> {
    service.view()
}

/// Tauri command: enable/disable one supported browser (App source only).
#[tauri::command]
pub fn browser_settings_set(
    service: State<'_, Arc<BrowserSettingsService>>,
    browser: String,
    enabled: bool,
) -> Result<Value, BrowserSettingsError> {
    service.set_browser(&browser, enabled)
}

/// Tauri command: acknowledge the first-use browser control prompt.
#[tauri::command]
pub fn browser_settings_ack(
    service: State<'_, Arc<BrowserSettingsService>>,
) -> Result<Value, BrowserSettingsError> {
    service.acknowledge_first_use()
}

/// Tauri command: grant or revoke `mcpBrowserControl` for MCP/plugin callers.
#[tauri::command]
pub fn browser_settings_mcp_grant(
    service: State<'_, Arc<BrowserSettingsService>>,
    granted: bool,
) -> Result<Value, BrowserSettingsError> {
    service.set_mcp_grant(granted)
}
