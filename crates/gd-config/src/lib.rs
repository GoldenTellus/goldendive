//! Configuration loading, provider references and secret resolution.
#![forbid(unsafe_code)]

pub mod config;

pub use config::{Config, ConfigError, ProviderConfig, SecretEnv};
