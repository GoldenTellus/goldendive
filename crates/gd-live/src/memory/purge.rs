//! Scoped and full deletion across all four fastbrain tables.

use rusqlite::params;

use super::error::MemoryError;
use super::store::SqliteMemoryStore;
use super::types::PurgeReport;

const PURGE_BATCH: usize = 512;

impl SqliteMemoryStore {
    /// Delete every row in all four tables (including any checkpoints).
    pub fn purge_all(&self) -> Result<PurgeReport, MemoryError> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let report = PurgeReport {
            tasks: tx.execute("DELETE FROM tasks", [])? as u64,
            files: tx.execute("DELETE FROM files", [])? as u64,
            history_items: tx.execute("DELETE FROM history_items", [])? as u64,
            history_blobs: tx.execute("DELETE FROM history_blobs", [])? as u64,
        };
        tx.commit()?;
        Ok(report)
    }

    /// Delete tasks, files, history items and blobs belonging to `prefix`
    /// (empty prefix purges everything). History rows match by `scope_key` or
    /// by a prefixed `frame_blob_id`/`audio_blob_id`; referenced blobs are
    /// removed once unreferenced. Work is done in bounded batches. Scope keys
    /// should end with `/` (matching upstream) to avoid sibling prefix hits.
    pub fn purge_scope(&self, prefix: &str) -> Result<PurgeReport, MemoryError> {
        if prefix.is_empty() {
            return self.purge_all();
        }
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let plen = Self::char_len_i64(prefix);
        let mut report = PurgeReport {
            tasks: tx.execute(
                "DELETE FROM tasks WHERE substr(task_id, 1, ?1) = ?2",
                params![plen, prefix],
            )? as u64,
            files: tx.execute(
                "DELETE FROM files WHERE substr(path, 1, ?1) = ?2",
                params![plen, prefix],
            )? as u64,
            history_items: 0,
            history_blobs: 0,
        };
        loop {
            let batch: Vec<(i64, Option<String>, Option<String>)> = {
                let mut stmt = tx.prepare(
                    "SELECT step_id, frame_blob_id, audio_blob_id FROM history_items \
                     WHERE scope_key = ?1 OR (scope_key = '' AND ( \
                         (frame_blob_id IS NOT NULL AND substr(frame_blob_id, 1, ?2) = ?3) OR \
                         (audio_blob_id IS NOT NULL AND substr(audio_blob_id, 1, ?2) = ?3))) \
                     ORDER BY step_id ASC LIMIT ?4",
                )?;
                let rows = stmt
                    .query_map(params![prefix, plen, prefix, PURGE_BATCH as i64], |row| {
                        Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                rows
            };
            if batch.is_empty() {
                break;
            }
            let count = batch.len();
            for (step_id, frame, audio) in batch {
                tx.execute(
                    "DELETE FROM history_items WHERE step_id = ?1",
                    params![step_id],
                )?;
                report.history_items += 1;
                for blob_id in [frame, audio].into_iter().flatten() {
                    report.history_blobs += tx.execute(
                        "DELETE FROM history_blobs WHERE blob_id = ?1 AND NOT EXISTS ( \
                             SELECT 1 FROM history_items \
                             WHERE frame_blob_id = ?1 OR audio_blob_id = ?1)",
                        params![blob_id],
                    )? as u64;
                }
            }
            if count < PURGE_BATCH {
                break;
            }
        }
        report.history_blobs += tx.execute(
            "DELETE FROM history_blobs WHERE substr(blob_id, 1, ?1) = ?2 AND NOT EXISTS ( \
                 SELECT 1 FROM history_items \
                 WHERE frame_blob_id = history_blobs.blob_id OR audio_blob_id = history_blobs.blob_id)",
            params![plen, prefix],
        )? as u64;
        tx.commit()?;
        Ok(report)
    }

    /// Clear/revoke a scope: removes its checkpoint, history/backfill rows,
    /// tasks, files and blobs (same semantics as [`Self::purge_scope`]).
    pub fn clear_scope(&self, scope: &str) -> Result<PurgeReport, MemoryError> {
        self.purge_scope(scope)
    }
}
