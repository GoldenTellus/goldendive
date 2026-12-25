use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension, Row};

use super::{Task, TaskStatus, TaskStoreError};

/// Exact upstream schema plus the two indexes. Upstream creates the indexes
/// only for `:memory:` stores; creating them for file stores too is
/// idempotent and keeps query plans identical across both modes.
pub(super) const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS tasks (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  title TEXT NOT NULL,
  status TEXT NOT NULL CHECK (status IN ('active','queued','done')),
  created REAL NOT NULL,
  updated REAL NOT NULL
);
CREATE TABLE IF NOT EXISTS notes (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  task_id INTEGER,
  text TEXT NOT NULL,
  created REAL NOT NULL
);
CREATE TABLE IF NOT EXISTS history (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  task_id INTEGER,
  session TEXT,
  kind TEXT NOT NULL,
  text TEXT NOT NULL,
  created REAL NOT NULL
);
CREATE INDEX IF NOT EXISTS notes_by_task ON notes(task_id);
CREATE INDEX IF NOT EXISTS tasks_by_status ON tasks(status);
"#;

pub(super) fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs_f64())
        .unwrap_or(0.0)
}

pub(super) fn raw_row(row: &Row<'_>) -> rusqlite::Result<(i64, String, String)> {
    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
}

pub(super) fn to_task(raw: (i64, String, String)) -> Result<Task, TaskStoreError> {
    let (id, title, status) = raw;
    let status = TaskStatus::parse(&status).ok_or(TaskStoreError::InvalidStatus(status))?;
    Ok(Task { id, title, status })
}

pub(super) fn to_tasks(raw: Vec<(i64, String, String)>) -> Result<Vec<Task>, TaskStoreError> {
    raw.into_iter().map(to_task).collect()
}

pub(super) fn select_tasks(
    conn: &Connection,
    status: Option<TaskStatus>,
) -> Result<Vec<Task>, TaskStoreError> {
    let raw = if let Some(status) = status {
        let mut stmt =
            conn.prepare("SELECT id, title, status FROM tasks WHERE status=? ORDER BY id")?;
        let rows = stmt
            .query_map(params![status.as_str()], raw_row)?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    } else {
        let mut stmt = conn.prepare("SELECT id, title, status FROM tasks ORDER BY id")?;
        let rows = stmt
            .query_map(params![], raw_row)?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };
    to_tasks(raw)
}

pub(super) fn fetch_task(conn: &Connection, task_id: i64) -> Result<Option<Task>, TaskStoreError> {
    let raw = conn
        .query_row(
            "SELECT id, title, status FROM tasks WHERE id=?",
            params![task_id],
            raw_row,
        )
        .optional()?;
    raw.map(to_task).transpose()
}

pub(super) fn task_exists(conn: &Connection, task_id: i64) -> rusqlite::Result<bool> {
    Ok(conn
        .query_row("SELECT 1 FROM tasks WHERE id=?", params![task_id], |_| {
            Ok(())
        })
        .optional()?
        .is_some())
}

pub(super) fn has_active(conn: &Connection) -> rusqlite::Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM tasks WHERE status='active' LIMIT 1",
            params![],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

pub(super) fn deactivate(conn: &Connection, now: f64) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE tasks SET status='queued', updated=? WHERE status='active'",
        params![now],
    )
}

pub(super) fn insert_note(
    conn: &Connection,
    task_id: Option<i64>,
    text: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO notes (task_id, text, created) VALUES (?,?,?)",
        params![task_id, text, now_secs()],
    )?;
    Ok(())
}

pub(super) fn insert_log(
    conn: &Connection,
    session: &str,
    kind: &str,
    text: &str,
    task_id: Option<i64>,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO history (task_id, session, kind, text, created) VALUES (?,?,?,?,?)",
        params![task_id, session, kind, text, now_secs()],
    )?;
    Ok(())
}
