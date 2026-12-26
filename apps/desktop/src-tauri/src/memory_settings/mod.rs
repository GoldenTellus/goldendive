//! Desktop fastbrain memory settings wrapper over the shared gd-live service.

pub mod commands;
#[cfg(test)]
mod tests;

use gd_platform::StatePaths;

pub use gd_live::memory::{
    MemoryActionView, MemorySettingsError, MemorySettingsService, MemorySettingsView,
    MemoryTableStatsView, MEMORY_DB_FILE,
};

/// Build the desktop memory settings service for the current user's state dir.
pub fn from_environment() -> MemorySettingsService {
    MemorySettingsService::from_path(
        StatePaths::current().map(|paths| paths.state_dir.join(MEMORY_DB_FILE)),
    )
}
