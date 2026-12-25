//! Tauri command surface for explicit helper process lifecycle.
//!
//! Async Tauri commands taking `State<'_>` must return `Result`; these commands
//! always resolve with a structured status payload (failure states are fields,
//! not transport errors) so the UI can show honest auth/lifecycle errors.

use std::sync::Arc;

use tauri::State;

use crate::helper::manager::{HelperLifecycleStatus, HelperManager};

/// Tauri command: start the helper (no-op report if already running/healthy).
#[tauri::command]
pub async fn helper_start(
    manager: State<'_, Arc<HelperManager>>,
    socket_path: Option<String>,
) -> Result<HelperLifecycleStatus, String> {
    let manager = manager.inner().clone();
    let fallback = manager.clone();
    Ok(
        tauri::async_runtime::spawn_blocking(move || manager.start(socket_path.as_deref()))
            .await
            .unwrap_or_else(|_| fallback.status()),
    )
}

/// Tauri command: stop only a helper started by this app.
#[tauri::command]
pub async fn helper_stop(
    manager: State<'_, Arc<HelperManager>>,
) -> Result<HelperLifecycleStatus, String> {
    let manager = manager.inner().clone();
    let fallback = manager.clone();
    Ok(tauri::async_runtime::spawn_blocking(move || manager.stop())
        .await
        .unwrap_or_else(|_| fallback.status()))
}

/// Tauri command: probe + report helper lifecycle/owned/external/auth state.
#[tauri::command]
pub async fn helper_status(
    manager: State<'_, Arc<HelperManager>>,
) -> Result<HelperLifecycleStatus, String> {
    let manager = manager.inner().clone();
    let fallback = manager.clone();
    Ok(
        tauri::async_runtime::spawn_blocking(move || manager.status())
            .await
            .unwrap_or_else(|_| fallback.status()),
    )
}
