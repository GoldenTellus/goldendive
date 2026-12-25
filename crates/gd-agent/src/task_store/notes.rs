use rusqlite::{params, OptionalExtension};

use super::schema;
use super::{TaskStore, TaskStoreError};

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
}
