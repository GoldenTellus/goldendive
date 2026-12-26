//! Tauri command surface for the Connected Agents settings panel.

use std::sync::Arc;

use tauri::State;

use super::{ConnectedAgentsService, ConnectedAgentsView};

/// Tauri command: static client presets plus a bounded loopback `/health` probe.
#[tauri::command]
pub async fn connected_agents_get(
    service: State<'_, Arc<ConnectedAgentsService>>,
) -> Result<ConnectedAgentsView, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.view())
        .await
        .map_err(|error| format!("connected agents probe task failed: {error}"))
}
