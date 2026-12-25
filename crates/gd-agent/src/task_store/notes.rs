use rusqlite::{params, OptionalExtension};

use super::schema;
use super::{TaskStore, TaskStoreError};

/// One `history` table row.
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryRecord {
    pub id: i64,
    pub task_id: Option<i64>,
    pub session: Option<String>,
    pub kind: String,
    pub text: String,
    pub created: f64,
}

impl TaskStore {
    /// New note ids and their targets since `note_id`, without loading text.
    pub fn note_targets_since(
        &self,
        note_id: i64,
    ) -> Result<Vec<(i64, Option<i64>)>, TaskStoreError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare("SELECT id, task_id FROM notes WHERE id > ? ORDER BY id")?;
        let rows = stmt
            .query_map(params![note_id], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Save a note to the active task, or leave it unassigned when none is
    /// active.
    pub fn note(&self, text: &str) -> Result<(), TaskStoreError> {
        let conn = self.lock()?;
        let active_id: Option<i64> = conn
            .query_row(
                "SELECT id FROM tasks WHERE status='active' ORDER BY updated DESC",
                params![],
                |row| row.get(0),
            )
            .optional()?;
        schema::insert_note(&conn, active_id, text)?;
        Ok(())
    }

    /// Save a note to the chosen task; `None` leaves it unassigned.
    pub fn note_for(&self, task_id: Option<i64>, text: &str) -> Result<(), TaskStoreError> {
        let conn = self.lock()?;
        schema::insert_note(&conn, task_id, text)?;
        Ok(())
    }

    /// The last `limit` notes (optionally for one task) in ascending order.
    pub fn notes(&self, task_id: Option<i64>, limit: i64) -> Result<Vec<String>, TaskStoreError> {
        let conn = self.lock()?;
        let mut texts: Vec<String> = if let Some(task_id) = task_id {
            let mut stmt =
                conn.prepare("SELECT text FROM notes WHERE task_id=? ORDER BY id DESC LIMIT ?")?;
            let rows = stmt
                .query_map(params![task_id, limit], |row| row.get(0))?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        } else {
            let mut stmt = conn.prepare("SELECT text FROM notes ORDER BY id DESC LIMIT ?")?;
            let rows = stmt
                .query_map(params![limit], |row| row.get(0))?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };
        texts.reverse();
        Ok(texts)
    }

    /// Append a history row for the store's session.
    pub fn log(&self, kind: &str, text: &str, task_id: Option<i64>) -> Result<(), TaskStoreError> {
        let conn = self.lock()?;
        schema::insert_log(&conn, &self.session, kind, text, task_id)?;
        Ok(())
    }

    /// The last `limit` history rows (optionally filtered by kind) in ascending
    /// id order, matching [`Self::notes`] ordering.
    pub fn history(
        &self,
        kind: Option<&str>,
        limit: i64,
    ) -> Result<Vec<HistoryRecord>, TaskStoreError> {
        let conn = self.lock()?;
        let mut records = if let Some(kind) = kind {
            let mut stmt = conn.prepare(
                "SELECT id, task_id, session, kind, text, created \
                 FROM history WHERE kind=? ORDER BY id DESC LIMIT ?",
            )?;
            let rows = stmt
                .query_map(params![kind, limit], history_row)?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, task_id, session, kind, text, created \
                 FROM history ORDER BY id DESC LIMIT ?",
            )?;
            let rows = stmt
                .query_map(params![limit], history_row)?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };
        records.reverse();
        Ok(records)
    }

    /// Highest task id in the store (0 when empty); used to keep globally
    /// increasing session task ids across restarts.
    pub fn max_task_id(&self) -> Result<i64, TaskStoreError> {
        let conn = self.lock()?;
        let max: Option<i64> =
            conn.query_row("SELECT MAX(id) FROM tasks", params![], |row| row.get(0))?;
        Ok(max.unwrap_or(0))
    }
}

fn history_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryRecord> {
    Ok(HistoryRecord {
        id: row.get(0)?,
        task_id: row.get(1)?,
        session: row.get(2)?,
        kind: row.get(3)?,
        text: row.get(4)?,
        created: row.get(5)?,
    })
}
