//! Tauri command surface for BYOK/provider config.

use std::sync::Arc;

use tauri::State;

use crate::provider_config::{
    ConfigCommandError, ProviderConfigSaveInput, ProviderConfigService, ProviderConfigView,
};

/// Tauri command: read + validate config.json, reporting env key presence only.
#[tauri::command]
pub async fn provider_config_get(
    service: State<'_, Arc<ProviderConfigService>>,
) -> Result<ProviderConfigView, ConfigCommandError> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.load())
        .await
        .map_err(|_| ConfigCommandError::internal("provider_config_get task failed"))?
}

/// Tauri command: validate against gd-config, write config.json atomically and reload.
#[tauri::command]
pub async fn provider_config_save(
    service: State<'_, Arc<ProviderConfigService>>,
    input: ProviderConfigSaveInput,
) -> Result<ProviderConfigView, ConfigCommandError> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.save(input))
        .await
        .map_err(|_| ConfigCommandError::internal("provider_config_save task failed"))?
}
