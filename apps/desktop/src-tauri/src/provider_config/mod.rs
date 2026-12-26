//! BYOK/provider `config.json` desktop wrapper over the shared gd-config service.
//!
//! The shared service owns validation, atomic 0600 writes, symlink checks and
//! env-presence reporting; the desktop shell only resolves the per-user config
//! directory from StatePaths and exposes Tauri commands.

pub mod commands;
#[cfg(test)]
mod tests;

use gd_platform::StatePaths;

pub use gd_config::provider_service::{
    is_valid_env_name, ConfigCommandError, EnvLookup, ProviderConfigSaveInput,
    ProviderConfigService, ProviderConfigView, ProviderEntryView, ProviderInput,
    PROVIDER_CONFIG_NOTE,
};

/// Build the desktop provider config service for the current user's config dir.
pub fn from_environment() -> ProviderConfigService {
    ProviderConfigService::from_config_path(
        StatePaths::current().map(|paths| paths.config_dir.join("config.json")),
    )
}
