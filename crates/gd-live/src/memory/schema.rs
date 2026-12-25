//! Four-table fastbrain schema and idempotent migrations for existing DBs.

use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use super::error::MemoryError;

/// Exact upstream 4-table schema plus idempotent indexes added by migration.
pub(super) const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS tasks (
    task_id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    status TEXT NOT NULL,
    revision INTEGER NOT NULL DEFAULT 1,
    updated_at REAL NOT NULL,
    meta_json TEXT NOT NULL DEFAULT '{}'
);
CREATE TABLE IF NOT EXISTS files (
    path TEXT PRIMARY KEY,
    content TEXT NOT NULL,
    revision INTEGER NOT NULL DEFAULT 1,
    updated_at REAL NOT NULL
);
CREATE TABLE IF NOT EXISTS history_items (
    step_id INTEGER PRIMARY KEY,
    ts REAL NOT NULL,
    role TEXT NOT NULL,
    summary TEXT NOT NULL,
    frame_blob_id TEXT,
    audio_blob_id TEXT,
    receipt TEXT NOT NULL DEFAULT '',
    scope_key TEXT NOT NULL DEFAULT '',
    logical_step INTEGER NOT NULL DEFAULT 0,
    archived_at REAL NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS history_blobs (
    blob_id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    mime TEXT NOT NULL,
    width INTEGER DEFAULT 0,
    height INTEGER DEFAULT 0,
    src_width INTEGER DEFAULT 0,
    src_height INTEGER DEFAULT 0,
    data BLOB NOT NULL,
    created_at REAL NOT NULL
);
"#;

pub(super) fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs_f64())
        .unwrap_or(0.0)
}

pub(super) fn init(conn: &Connection) -> Result<(), MemoryError> {
    conn.execute_batch(SCHEMA)?;
    migrate(conn)
}

fn migrate(conn: &Connection) -> Result<(), MemoryError> {
    ensure_column(conn, "tasks", "meta_json", "TEXT NOT NULL DEFAULT '{}'")?;
    ensure_column(conn, "files", "revision", "INTEGER NOT NULL DEFAULT 1")?;
    ensure_column(conn, "history_items", "receipt", "TEXT NOT NULL DEFAULT ''")?;
    ensure_column(
        conn,
        "history_items",
        "scope_key",
        "TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_column(
        conn,
        "history_items",
        "logical_step",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(
        conn,
        "history_items",
        "archived_at",
        "REAL NOT NULL DEFAULT 0",
    )?;
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_history_scope_step
             ON history_items(scope_key, logical_step);
         CREATE INDEX IF NOT EXISTS idx_history_expiry
             ON history_items(archived_at);
         CREATE INDEX IF NOT EXISTS idx_history_frame_ref
             ON history_items(frame_blob_id);
         CREATE INDEX IF NOT EXISTS idx_history_audio_ref
             ON history_items(audio_blob_id);",
    )?;
    Ok(())
}

fn ensure_column(
    conn: &Connection,
    table: &str,
    column: &str,
    definition: &str,
) -> Result<(), MemoryError> {
    let existing: Vec<String> = {
        let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };
    if !existing.iter().any(|name| name == column) {
        conn.execute_batch(&format!(
            "ALTER TABLE {table} ADD COLUMN {column} {definition}"
        ))?;
    }
    Ok(())
}
