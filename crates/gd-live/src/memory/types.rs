//! Shared limits, records and reports for fastbrain memory.

use serde_json::Value;

pub use super::limits::*;

/// TTL and quota policy for fastbrain memory. `ttl_days == 0` or `max_bytes == 0`
/// disables that limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryBudget {
    pub ttl_days: u32,
    pub max_bytes: u64,
}

impl Default for MemoryBudget {
    fn default() -> Self {
        Self {
            ttl_days: DEFAULT_TTL_DAYS,
            max_bytes: DEFAULT_MAX_BYTES,
        }
    }
}

impl MemoryBudget {
    /// TTL in seconds (`0` when expiry is disabled).
    pub const fn ttl_seconds(self) -> u64 {
        self.ttl_days as u64 * 86_400
    }

    pub const fn ttl_enabled(self) -> bool {
        self.ttl_days > 0
    }

    pub const fn quota_enabled(self) -> bool {
        self.max_bytes > 0
    }
}

/// One `tasks` row.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskRecord {
    pub task_id: String,
    pub title: String,
    pub status: String,
    pub revision: u64,
    pub updated_at: f64,
    pub meta: Value,
}

/// One VFS `files` row.
#[derive(Debug, Clone, PartialEq)]
pub struct FileRecord {
    pub path: String,
    pub content: String,
    pub revision: u64,
    pub updated_at: f64,
}

/// One `history_items` row.
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryItemRecord {
    pub step_id: i64,
    pub ts: f64,
    pub role: String,
    pub summary: String,
    pub receipt: String,
    pub scope_key: String,
    pub logical_step: i64,
    pub archived_at: f64,
    pub frame_blob_id: Option<String>,
    pub audio_blob_id: Option<String>,
}

impl HistoryItemRecord {
    pub fn has_frame(&self) -> bool {
        self.frame_blob_id.is_some()
    }
}

/// Dimensions stored alongside a `history_blobs` payload.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BlobDims {
    pub width: u32,
    pub height: u32,
    pub src_width: u32,
    pub src_height: u32,
}

impl BlobDims {
    pub const fn new(width: u32, height: u32, src_width: u32, src_height: u32) -> Self {
        Self {
            width,
            height,
            src_width,
            src_height,
        }
    }
}

/// One `history_blobs` row with decrypted payload.
#[derive(Debug, Clone, PartialEq)]
pub struct BlobRecord {
    pub blob_id: String,
    pub kind: String,
    pub mime: String,
    pub dims: BlobDims,
    pub data: Vec<u8>,
    pub created_at: f64,
}

/// Rows deleted per table by `purge_all` / `purge_scope` / `clear_scope`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PurgeReport {
    pub tasks: u64,
    pub files: u64,
    pub history_items: u64,
    pub history_blobs: u64,
}

impl PurgeReport {
    pub fn total(&self) -> u64 {
        self.tasks + self.files + self.history_items + self.history_blobs
    }
}

/// Row and approximate payload-byte counts for one table.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TableStats {
    pub rows: u64,
    pub bytes: u64,
}

/// Rows and managed payload bytes across the four fastbrain tables.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MemoryStats {
    pub tasks: TableStats,
    pub files: TableStats,
    pub history_items: TableStats,
    pub history_blobs: TableStats,
}

impl MemoryStats {
    pub fn total_rows(&self) -> u64 {
        self.tasks.rows + self.files.rows + self.history_items.rows + self.history_blobs.rows
    }

    pub fn total_bytes(&self) -> u64 {
        self.tasks.bytes + self.files.bytes + self.history_items.bytes + self.history_blobs.bytes
    }
}

/// Deterministic GC outcome for one `gc(now)` pass.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GcReport {
    pub expired_items: u64,
    pub expired_blobs: u64,
    pub expired_tasks: u64,
    pub expired_files: u64,
    pub orphan_blobs: u64,
    pub quota_evicted_items: u64,
    pub quota_evicted_blobs: u64,
    pub quota_evicted_files: u64,
    pub quota_evicted_tasks: u64,
    pub bytes_freed: u64,
}

/// Durable resume state stored in `files` under `<scope>vfs/.checkpoint.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckpointState {
    pub scope: String,
    pub step_id: i64,
    pub logical_step: i64,
    pub primary_goal: Option<String>,
    pub updated_at: f64,
}

impl CheckpointState {
    pub fn new(scope: impl Into<String>, step_id: i64) -> Self {
        Self {
            scope: scope.into(),
            step_id,
            logical_step: 0,
            primary_goal: None,
            updated_at: 0.0,
        }
    }
}
