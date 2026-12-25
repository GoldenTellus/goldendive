//! Task CRUD on the `tasks` table (redacted title/meta, revision bump on upsert).

use rusqlite::{params, OptionalExtension, Row};
use serde_json::Value;

use super::error::MemoryError;
use super::schema;
use super::store::SqliteMemoryStore;
use super::types::{
    TaskRecord, MAX_META_JSON_CHARS, MAX_STATUS_CHARS, MAX_TASK_ID_CHARS, MAX_TITLE_CHARS,
};

type TaskRow = (String, String, String, i64, f64, String);

fn raw_task(row: &Row<'_>) -> rusqlite::Result<TaskRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
    ))
}

impl SqliteMemoryStore {
    /// Insert or update a task. `title` and all string values inside `meta` are
    /// redacted before storage; updating an existing `task_id` bumps `revision`.
    pub fn put_task(
        &self,
        task_id: &str,
        title: &str,
        status: &str,
        meta: Option<&Value>,
    ) -> Result<(), MemoryError> {
        Self::require_non_empty("task_id", task_id, MAX_TASK_ID_CHARS)?;
        Self::require_non_empty("status", status, MAX_STATUS_CHARS)?;
        let title = self.redact(title);
        Self::check_len("title", &title, MAX_TITLE_CHARS)?;
        let meta_value = meta
            .cloned()
            .unwrap_or_else(|| Value::Object(Default::default()));
        let meta_safe = self.redactor.redact_json(&meta_value);
        let meta_json = serde_json::to_string(&meta_safe)
            .map_err(|err| MemoryError::InvalidJson(err.to_string()))?;
        Self::check_len("meta_json", &meta_json, MAX_META_JSON_CHARS)?;
        let sealed_title = self.seal_text(&title)?;
        let sealed_meta = self.seal_text(&meta_json)?;
        let now = schema::now_secs();
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO tasks (task_id, title, status, revision, updated_at, meta_json) \
             VALUES (?1, ?2, ?3, 1, ?4, ?5) \
             ON CONFLICT(task_id) DO UPDATE SET \
                 title=excluded.title, status=excluded.status, \
                 revision=tasks.revision + 1, updated_at=excluded.updated_at, \
                 meta_json=excluded.meta_json",
            params![task_id, sealed_title, status, now, sealed_meta],
        )?;
        Ok(())
    }

    /// Read one task by id.
    pub fn get_task(&self, task_id: &str) -> Result<Option<TaskRecord>, MemoryError> {
        let raw = {
            let conn = self.lock()?;
            conn.query_row(
                "SELECT task_id, title, status, revision, updated_at, meta_json \
                 FROM tasks WHERE task_id = ?1",
                params![task_id],
                raw_task,
            )
            .optional()?
        };
        raw.map(|row| self.decode_task(row)).transpose()
    }

    /// List tasks whose id starts with `prefix` (empty prefix lists all),
    /// ordered by `updated_at` then `task_id`.
    pub fn list_tasks(&self, prefix: &str) -> Result<Vec<TaskRecord>, MemoryError> {
        let rows = {
            let conn = self.lock()?;
            let mut stmt = conn.prepare(
                "SELECT task_id, title, status, revision, updated_at, meta_json \
                 FROM tasks WHERE substr(task_id, 1, ?1) = ?2 \
                 ORDER BY updated_at ASC, task_id ASC",
            )?;
            let plen = Self::char_len_i64(prefix);
            let rows = stmt
                .query_map(params![plen, prefix], raw_task)?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };
        rows.into_iter().map(|row| self.decode_task(row)).collect()
    }

    /// Delete a task; returns whether a row was removed.
    pub fn delete_task(&self, task_id: &str) -> Result<bool, MemoryError> {
        let conn = self.lock()?;
        Ok(conn.execute("DELETE FROM tasks WHERE task_id = ?1", params![task_id])? > 0)
    }

    fn decode_task(&self, row: TaskRow) -> Result<TaskRecord, MemoryError> {
        let (task_id, title, status, revision, updated_at, meta_json) = row;
        let title = self.open_text(&title)?;
        let meta_text = self.open_text(&meta_json)?;
        let meta: Value = if meta_text.trim().is_empty() {
            Value::Object(Default::default())
        } else {
            serde_json::from_str(&meta_text)
                .map_err(|err| MemoryError::InvalidJson(err.to_string()))?
        };
        Ok(TaskRecord {
            task_id,
            title,
            status,
            revision: u64::try_from(revision).unwrap_or(0),
            updated_at,
            meta,
        })
    }
}
