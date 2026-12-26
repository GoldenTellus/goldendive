//! Desktop settings bridge for the local fastbrain SQLite memory store
//! (`state_dir/fastbrain-memory.sqlite`). Uses the same `SqliteMemoryStore`
//! implementation as the live runtime: stats, explicit GC and confirmed clear.

pub mod commands;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use gd_live::memory::{
    MemoryError, MemoryStats, SqliteMemoryStore, DEFAULT_MAX_BYTES, DEFAULT_TTL_DAYS,
};
use gd_platform::StatePaths;
use serde::Serialize;

pub use commands::{memory_settings_clear, memory_settings_gc, memory_settings_get};

pub const MEMORY_DB_FILE: &str = "fastbrain-memory.sqlite";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryTableStatsView {
    pub name: String,
    pub rows: u64,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MemorySettingsView {
    pub path: String,
    pub exists: bool,
    /// ok | missing | invalid | unavailable
    pub state: String,
    pub ttl_days: u32,
    pub max_bytes: u64,
    pub tables: Vec<MemoryTableStatsView>,
    pub total_rows: u64,
    pub total_bytes: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MemorySettingsError {
    pub status: u16,
    pub code: String,
    pub message: String,
}

impl MemorySettingsError {
    fn new(status: u16, code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            status,
            code: code.into(),
            message: message.into(),
        }
    }

    fn from_memory(error: MemoryError) -> Self {
        let message = error.to_string();
        match error {
            MemoryError::Symlink(_) => Self::new(400, "insecure_memory_db", message),
            MemoryError::Poisoned => Self::new(500, "memory_store_poisoned", message),
            MemoryError::Io(_) | MemoryError::Sqlite(_) | MemoryError::Cipher(_) => {
                Self::new(500, "memory_store_io", message)
            }
            _ => Self::new(400, "invalid_memory_request", message),
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryActionView {
    pub view: MemorySettingsView,
    pub tasks: u64,
    pub files: u64,
    pub history_items: u64,
    pub history_blobs: u64,
    pub total: u64,
}

pub struct MemorySettingsService {
    path: Option<PathBuf>,
}

impl MemorySettingsService {
    pub fn from_environment() -> Self {
        let path = StatePaths::current().map(|paths| paths.state_dir.join(MEMORY_DB_FILE));
        Self { path }
    }

    pub fn with_path(path: impl Into<PathBuf>) -> Self {
        Self {
            path: Some(path.into()),
        }
    }

    fn path(&self) -> Result<&PathBuf, MemorySettingsError> {
        self.path.as_ref().ok_or_else(|| {
            MemorySettingsError::new(
                503,
                "memory_settings_unavailable",
                "cannot resolve the per-user state directory (HOME is not set)",
            )
        })
    }

    pub fn view(&self) -> MemorySettingsView {
        let Some(path) = self.path.as_ref() else {
            return self.empty_view(
                "",
                "unavailable",
                Some("state directory unavailable".into()),
            );
        };
        let display = path.display().to_string();
        if !path.is_file() {
            return self.empty_view(&display, "missing", None);
        }
        match SqliteMemoryStore::open(path) {
            Ok(store) => match store.stats() {
                Ok(stats) => self.stats_view(&display, &store, stats),
                Err(error) => self.empty_view(&display, "invalid", Some(error.to_string())),
            },
            Err(error) => self.empty_view(&display, "invalid", Some(error.to_string())),
        }
    }

    pub fn gc(&self) -> Result<MemoryActionView, MemorySettingsError> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs_f64())
            .unwrap_or(0.0);
        self.gc_at(now)
    }

    pub fn gc_at(&self, now: f64) -> Result<MemoryActionView, MemorySettingsError> {
        let path = self.path()?;
        let store = SqliteMemoryStore::open(path).map_err(MemorySettingsError::from_memory)?;
        let report = store.gc(now).map_err(MemorySettingsError::from_memory)?;
        let view = self.view_from_store(path, &store)?;
        Ok(MemoryActionView {
            view,
            tasks: report.expired_tasks + report.quota_evicted_tasks,
            files: report.expired_files + report.quota_evicted_files,
            history_items: report.expired_items + report.quota_evicted_items,
            history_blobs: report.expired_blobs + report.quota_evicted_blobs + report.orphan_blobs,
            total: 0,
        }
        .with_total())
    }

    pub fn clear(&self, confirm: bool) -> Result<MemoryActionView, MemorySettingsError> {
        if !confirm {
            return Err(MemorySettingsError::new(
                400,
                "confirmation_required",
                "clearing fastbrain memory requires explicit confirmation",
            ));
        }
        let path = self.path()?;
        let store = SqliteMemoryStore::open(path).map_err(MemorySettingsError::from_memory)?;
        let report = store
            .purge_all()
            .map_err(MemorySettingsError::from_memory)?;
        let view = self.view_from_store(path, &store)?;
        Ok(MemoryActionView {
            view,
            tasks: report.tasks,
            files: report.files,
            history_items: report.history_items,
            history_blobs: report.history_blobs,
            total: 0,
        }
        .with_total())
    }

    fn view_from_store(
        &self,
        path: &std::path::Path,
        store: &SqliteMemoryStore,
    ) -> Result<MemorySettingsView, MemorySettingsError> {
        let stats = store.stats().map_err(MemorySettingsError::from_memory)?;
        Ok(self.stats_view(&path.display().to_string(), store, stats))
    }

    fn stats_view(
        &self,
        path: &str,
        store: &SqliteMemoryStore,
        stats: MemoryStats,
    ) -> MemorySettingsView {
        let budget = store.budget();
        MemorySettingsView {
            path: path.to_string(),
            exists: true,
            state: "ok".into(),
            ttl_days: budget.ttl_days,
            max_bytes: budget.max_bytes,
            tables: table_views(stats),
            total_rows: stats.total_rows(),
            total_bytes: stats.total_bytes(),
            error: None,
        }
    }

    fn empty_view(&self, path: &str, state: &str, error: Option<String>) -> MemorySettingsView {
        MemorySettingsView {
            path: path.to_string(),
            exists: false,
            state: state.to_string(),
            ttl_days: DEFAULT_TTL_DAYS,
            max_bytes: DEFAULT_MAX_BYTES,
            tables: Vec::new(),
            total_rows: 0,
            total_bytes: 0,
            error,
        }
    }
}

impl MemoryActionView {
    fn with_total(mut self) -> Self {
        self.total = self.tasks + self.files + self.history_items + self.history_blobs;
        self
    }
}

fn table_views(stats: MemoryStats) -> Vec<MemoryTableStatsView> {
    vec![
        MemoryTableStatsView {
            name: "tasks".into(),
            rows: stats.tasks.rows,
            bytes: stats.tasks.bytes,
        },
        MemoryTableStatsView {
            name: "files".into(),
            rows: stats.files.rows,
            bytes: stats.files.bytes,
        },
        MemoryTableStatsView {
            name: "history_items".into(),
            rows: stats.history_items.rows,
            bytes: stats.history_items.bytes,
        },
        MemoryTableStatsView {
            name: "history_blobs".into(),
            rows: stats.history_blobs.rows,
            bytes: stats.history_blobs.bytes,
        },
    ]
}
