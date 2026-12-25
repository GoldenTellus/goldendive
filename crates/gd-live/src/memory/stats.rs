//! Row and managed-payload byte statistics across the four fastbrain tables.

use rusqlite::Connection;

use super::error::MemoryError;
use super::store::SqliteMemoryStore;
use super::types::{MemoryStats, TableStats};

const TASKS_STATS_SQL: &str = "SELECT COUNT(*), COALESCE(SUM( \
    COALESCE(length(CAST(task_id AS BLOB)), 0) + \
    COALESCE(length(CAST(title AS BLOB)), 0) + \
    COALESCE(length(CAST(status AS BLOB)), 0) + \
    COALESCE(length(CAST(meta_json AS BLOB)), 0)), 0) FROM tasks";

const FILES_STATS_SQL: &str = "SELECT COUNT(*), COALESCE(SUM( \
    COALESCE(length(CAST(path AS BLOB)), 0) + \
    COALESCE(length(CAST(content AS BLOB)), 0)), 0) FROM files";

const HISTORY_ITEMS_STATS_SQL: &str = "SELECT COUNT(*), COALESCE(SUM( \
    COALESCE(length(CAST(role AS BLOB)), 0) + \
    COALESCE(length(CAST(summary AS BLOB)), 0) + \
    COALESCE(length(CAST(receipt AS BLOB)), 0) + \
    COALESCE(length(CAST(scope_key AS BLOB)), 0) + \
    COALESCE(length(CAST(frame_blob_id AS BLOB)), 0) + \
    COALESCE(length(CAST(audio_blob_id AS BLOB)), 0)), 0) FROM history_items";

const HISTORY_BLOBS_STATS_SQL: &str = "SELECT COUNT(*), COALESCE(SUM( \
    COALESCE(length(CAST(blob_id AS BLOB)), 0) + \
    COALESCE(length(CAST(kind AS BLOB)), 0) + \
    COALESCE(length(CAST(mime AS BLOB)), 0) + \
    COALESCE(length(data), 0)), 0) FROM history_blobs";

pub(super) fn stats_conn(conn: &Connection) -> Result<MemoryStats, MemoryError> {
    Ok(MemoryStats {
        tasks: table_stats(conn, TASKS_STATS_SQL)?,
        files: table_stats(conn, FILES_STATS_SQL)?,
        history_items: table_stats(conn, HISTORY_ITEMS_STATS_SQL)?,
        history_blobs: table_stats(conn, HISTORY_BLOBS_STATS_SQL)?,
    })
}

fn table_stats(conn: &Connection, sql: &str) -> Result<TableStats, MemoryError> {
    let (rows, bytes): (i64, i64) =
        conn.query_row(sql, [], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(TableStats {
        rows: u64::try_from(rows.max(0)).unwrap_or(0),
        bytes: u64::try_from(bytes.max(0)).unwrap_or(0),
    })
}

impl SqliteMemoryStore {
    /// Current row and managed-payload byte counts per table.
    pub fn stats(&self) -> Result<MemoryStats, MemoryError> {
        let conn = self.lock()?;
        stats_conn(&conn)
    }
}
