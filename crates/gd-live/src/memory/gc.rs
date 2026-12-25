//! TTL expiry and GC entry point for fastbrain memory.

use rusqlite::params;

use super::error::MemoryError;
use super::quota::{delete_orphan_media_blobs, enforce_quota};
use super::store::SqliteMemoryStore;
use super::types::GcReport;

impl SqliteMemoryStore {
    /// Enforce the configured 7-day TTL and total payload quota at timestamp
    /// `now` (Unix seconds). Expired rows are removed across all four tables;
    /// orphan media blobs are cleaned; if the store is still over quota, the
    /// oldest history items (then blobs, files, tasks) are evicted one row at
    /// a time deterministically until the budget fits.
    pub fn gc(&self, now: f64) -> Result<GcReport, MemoryError> {
        let mut report = GcReport::default();
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let before = super::stats::stats_conn(&tx)?;
        if self.budget.ttl_enabled() {
            let cutoff = now - self.budget.ttl_seconds() as f64;
            report.expired_items = tx.execute(
                "DELETE FROM history_items WHERE archived_at > 0 AND archived_at < ?1",
                params![cutoff],
            )? as u64;
            report.expired_tasks = tx.execute(
                "DELETE FROM tasks WHERE updated_at > 0 AND updated_at < ?1",
                params![cutoff],
            )? as u64;
            report.expired_files = tx.execute(
                "DELETE FROM files WHERE updated_at > 0 AND updated_at < ?1",
                params![cutoff],
            )? as u64;
            report.expired_blobs = tx.execute(
                "DELETE FROM history_blobs WHERE created_at > 0 AND created_at < ?1 \
                 AND NOT EXISTS (SELECT 1 FROM history_items \
                     WHERE frame_blob_id = history_blobs.blob_id \
                        OR audio_blob_id = history_blobs.blob_id)",
                params![cutoff],
            )? as u64;
        }
        report.orphan_blobs += delete_orphan_media_blobs(&tx)? as u64;
        if self.budget.quota_enabled() {
            enforce_quota(&tx, self.budget.max_bytes, &mut report)?;
        }
        let after = super::stats::stats_conn(&tx)?;
        tx.commit()?;
        if !self.in_memory {
            let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)");
        }
        report.bytes_freed = before.total_bytes().saturating_sub(after.total_bytes());
        Ok(report)
    }
}
