//! Tauri command surface for read-only local Skills discovery.

use std::sync::Arc;

use tauri::State;

use super::{SkillDetailView, SkillsSettingsError, SkillsSettingsService, SkillsSettingsView};

/// Tauri command: read local/synced playbooks, plugin manifests and catalog summary.
#[tauri::command]
pub fn skills_settings_get(service: State<'_, Arc<SkillsSettingsService>>) -> SkillsSettingsView {
    service.view()
}

/// Tauri command: read one playbook/skill body by id (`local:<stem>` or `synced:<stem>`).
#[tauri::command]
pub fn skills_settings_read(
    service: State<'_, Arc<SkillsSettingsService>>,
    id: String,
) -> Result<SkillDetailView, SkillsSettingsError> {
    service.read(&id)
}
