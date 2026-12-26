//! Configuration loading, provider references and secret resolution.
#![forbid(unsafe_code)]

pub mod config;
pub mod provider_service;

pub use config::{Config, ConfigError, ProcessEnv, ProviderConfig, SecretEnv, MAX_CONFIG_BYTES};
pub use provider_service::{
    is_valid_env_name, ConfigCommandError, EnvLookup, ProviderConfigSaveInput,
    ProviderConfigService, ProviderConfigView, ProviderEntryView, ProviderInput,
    PROVIDER_CONFIG_NOTE,
};
