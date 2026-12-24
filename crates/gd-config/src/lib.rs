//! Configuration loading, provider references and secret resolution.
#![forbid(unsafe_code)]

pub mod config;

pub use config::{Config, ConfigError, ProcessEnv, ProviderConfig, SecretEnv, MAX_CONFIG_BYTES};
