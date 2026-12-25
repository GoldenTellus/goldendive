//! Deterministic quota eviction and orphan blob cleanup helpers for GC.

use rusqlite::{params, Connection, OptionalExtension};

use super::error::MemoryError;
use super::types::GcReport;

pub(super) fn enforce_quota(
    tx: &rusqlite::Transaction<'_>,
    max_bytes: u64,
    report: &mut GcReport,
) -> Result<(), MemoryError> {
    let mut total = super::stats::stats_conn(tx)?.total_bytes();
    let mut guard = 0usize;
    while total > max_bytes && guard < 1_000_000 {
        guard += 1;
        let overflow = total - max_bytes;
        let mut freed = 0u64;
        while freed < overflow {
            let Some(bytes) = evict_oldest_row(tx, report)? else {
                break;
            };
            if bytes == 0 {
                break;
            }
            freed = freed.saturating_add(bytes);
        }
        let next = super::stats::stats_conn(tx)?.total_bytes();
        if next >= total {
            break;
        }
        total = next;
    }
    Ok(())
}

fn evict_oldest_row(
    tx: &rusqlite::Transaction<'_>,
    report: &mut GcReport,
) -> Result<Option<u64>, MemoryError> {
    let item: Option<(i64, Option<String>, Option<String>, i64)> = tx
        .query_row(
            "SELECT step_id, frame_blob_id, audio_blob_id, \
                COALESCE(length(CAST(role AS BLOB)), 0) + \
                COALESCE(length(CAST(summary AS BLOB)), 0) + \
                COALESCE(length(CAST(receipt AS BLOB)), 0) + \
                COALESCE(length(CAST(scope_key AS BLOB)), 0) + \
                COALESCE(length(CAST(frame_blob_id AS BLOB)), 0) + \
                COALESCE(length(CAST(audio_blob_id AS BLOB)), 0) \
             FROM history_items ORDER BY archived_at ASC, step_id ASC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    if let Some((step_id, frame, audio, row_bytes)) = item {
        tx.execute(
            "DELETE FROM history_items WHERE step_id = ?1",
            params![step_id],
        )?;
        report.quota_evicted_items += 1;
        let mut freed = u64::try_from(row_bytes.max(0)).unwrap_or(0);
        for blob_id in [frame, audio].into_iter().flatten() {
            if let Some(bytes) = delete_blob_if_unreferenced(tx, &blob_id)? {
                freed = freed.saturating_add(bytes);
                report.quota_evicted_blobs += 1;
            }
        }
        return Ok(Some(freed));
    }
    let blob: Option<(String, i64)> = tx
        .query_row(
            "SELECT blob_id, COALESCE(length(CAST(blob_id AS BLOB)), 0) + \
                COALESCE(length(CAST(kind AS BLOB)), 0) + \
                COALESCE(length(CAST(mime AS BLOB)), 0) + COALESCE(length(data), 0) \
             FROM history_blobs ORDER BY created_at ASC, blob_id ASC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((blob_id, bytes)) = blob {
        tx.execute(
            "DELETE FROM history_blobs WHERE blob_id = ?1",
            params![blob_id],
        )?;
        report.quota_evicted_blobs += 1;
        return Ok(Some(u64::try_from(bytes.max(0)).unwrap_or(0)));
    }
    let file: Option<(String, i64)> = tx
        .query_row(
            "SELECT path, COALESCE(length(CAST(path AS BLOB)), 0) + \
                COALESCE(length(CAST(content AS BLOB)), 0) \
             FROM files ORDER BY updated_at ASC, path ASC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((path, bytes)) = file {
        tx.execute("DELETE FROM files WHERE path = ?1", params![path])?;
        report.quota_evicted_files += 1;
        return Ok(Some(u64::try_from(bytes.max(0)).unwrap_or(0)));
    }
    let task: Option<(String, i64)> = tx
        .query_row(
            "SELECT task_id, COALESCE(length(CAST(task_id AS BLOB)), 0) + \
                COALESCE(length(CAST(title AS BLOB)), 0) + \
                COALESCE(length(CAST(status AS BLOB)), 0) + \
                COALESCE(length(CAST(meta_json AS BLOB)), 0) \
             FROM tasks ORDER BY updated_at ASC, task_id ASC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((task_id, bytes)) = task {
        tx.execute("DELETE FROM tasks WHERE task_id = ?1", params![task_id])?;
        report.quota_evicted_tasks += 1;
        return Ok(Some(u64::try_from(bytes.max(0)).unwrap_or(0)));
    }
    Ok(None)
}

fn delete_blob_if_unreferenced(
    conn: &Connection,
    blob_id: &str,
) -> Result<Option<u64>, MemoryError> {
    let referenced: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM history_items WHERE frame_blob_id = ?1 OR audio_blob_id = ?1)",
        params![blob_id],
        |row| row.get(0),
    )?;
    if referenced {
        return Ok(None);
    }
    let bytes: Option<i64> = conn
        .query_row(
            "SELECT COALESCE(length(CAST(blob_id AS BLOB)), 0) + \
                COALESCE(length(CAST(kind AS BLOB)), 0) + \
                COALESCE(length(CAST(mime AS BLOB)), 0) + COALESCE(length(data), 0) \
             FROM history_blobs WHERE blob_id = ?1",
            params![blob_id],
            |row| row.get(0),
        )
        .optional()?;
    let Some(bytes) = bytes else {
        return Ok(None);
    };
    conn.execute(
        "DELETE FROM history_blobs WHERE blob_id = ?1",
        params![blob_id],
    )?;
    Ok(Some(u64::try_from(bytes.max(0)).unwrap_or(0)))
}

pub(super) fn delete_orphan_media_blobs(conn: &Connection) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM history_blobs WHERE \
            (kind IN ('frame', 'audio') OR blob_id LIKE '%frame:%' OR blob_id LIKE '%audio:%') \
            AND NOT EXISTS (SELECT 1 FROM history_items \
                WHERE frame_blob_id = history_blobs.blob_id \
                   OR audio_blob_id = history_blobs.blob_id)",
        [],
    )
}
