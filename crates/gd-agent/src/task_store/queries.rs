use rusqlite::{params, OptionalExtension};

use super::schema;
use super::{Task, TaskStatus, TaskStore, TaskStoreError};

impl TaskStore {
    /// Add a task. A new task becomes active if `activate` is true or no task
    /// is active; otherwise it is queued. Activates and inserts atomically.
    pub fn add(&self, title: &str, activate: bool) -> Result<Task, TaskStoreError> {
        let mut conn = self.lock()?;
        let now = schema::now_secs();
        let tx = conn.transaction()?;
        let status = if activate || !schema::has_active(&tx)? {
            schema::deactivate(&tx, now)?;
            TaskStatus::Active
        } else {
            TaskStatus::Queued
        };
        tx.execute(
            "INSERT INTO tasks (title, status, created, updated) VALUES (?,?,?,?)",
            params![title, status.as_str(), now, now],
        )?;
        let id = tx.last_insert_rowid();
        tx.commit()?;
        schema::insert_log(&conn, &self.session, "task_add", title, Some(id))?;
        Ok(Task {
            id,
            title: title.to_owned(),
            status,
        })
    }

    /// Put the active task, if any, back in the queue.
    pub fn requeue_active(&self) -> Result<(), TaskStoreError> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        schema::deactivate(&tx, schema::now_secs())?;
        tx.commit()?;
        Ok(())
    }

    /// Make `task_id` active, optionally replacing its title with `revision`.
    /// Returns `None` if the task does not exist.
    pub fn activate(
        &self,
        task_id: i64,
        revision: Option<&str>,
    ) -> Result<Option<Task>, TaskStoreError> {
        let mut conn = self.lock()?;
        if !schema::task_exists(&conn, task_id)? {
            return Ok(None);
        }
        let now = schema::now_secs();
        let tx = conn.transaction()?;
        schema::deactivate(&tx, now)?;
        tx.execute(
            "UPDATE tasks SET status='active', title=COALESCE(?, title), updated=? WHERE id=?",
            params![revision, now, task_id],
        )?;
        tx.commit()?;
        schema::insert_log(&conn, &self.session, "task_activate", "", Some(task_id))?;
        schema::fetch_task(&conn, task_id)
    }

    /// Mark `task_id` done. Returns `None` if the task does not exist.
    pub fn done(&self, task_id: i64) -> Result<Option<Task>, TaskStoreError> {
        let conn = self.lock()?;
        if !schema::task_exists(&conn, task_id)? {
            return Ok(None);
        }
        conn.execute(
            "UPDATE tasks SET status='done', updated=? WHERE id=?",
            params![schema::now_secs(), task_id],
        )?;
        schema::insert_log(&conn, &self.session, "task_done", "", Some(task_id))?;
        schema::fetch_task(&conn, task_id)
    }

    /// Fetch one task by id.
    pub fn get(&self, task_id: i64) -> Result<Option<Task>, TaskStoreError> {
        let conn = self.lock()?;
        schema::fetch_task(&conn, task_id)
    }

    /// The current active task (most recently updated if more than one).
    pub fn active(&self) -> Result<Option<Task>, TaskStoreError> {
        let conn = self.lock()?;
        let raw = conn
            .query_row(
                "SELECT id, title, status FROM tasks WHERE status='active' ORDER BY updated DESC",
                params![],
                schema::raw_row,
            )
            .optional()?;
        raw.map(schema::to_task).transpose()
    }

    /// All tasks optionally filtered by status, ordered by id ascending.
    pub fn list(&self, status: Option<TaskStatus>) -> Result<Vec<Task>, TaskStoreError> {
        let conn = self.lock()?;
        schema::select_tasks(&conn, status)
    }

    /// Return open tasks plus the newest finished tasks for observe, in list
    /// order, along with the count of omitted tasks.
    pub fn for_observe(&self, finished_kept: i64) -> Result<(Vec<Task>, i64), TaskStoreError> {
        let conn = self.lock()?;
        let limit = finished_kept.max(0);
        let cutoff: Option<i64> = conn
            .query_row(
                "SELECT id FROM tasks WHERE status='done' ORDER BY id DESC LIMIT 1 OFFSET ?",
                params![limit],
                |row| row.get(0),
            )
            .optional()?;
        let Some(cutoff) = cutoff else {
            return Ok((schema::select_tasks(&conn, None)?, 0));
        };
        let mut stmt = conn.prepare(
            "SELECT id, title, status FROM tasks \
             WHERE status IN ('active','queued') AND id<? \
             UNION ALL SELECT id, title, status FROM tasks WHERE id>? ORDER BY id",
        )?;
        let raw = stmt
            .query_map(params![cutoff, cutoff], schema::raw_row)?
            .collect::<Result<Vec<_>, _>>()?;
        let visible = schema::to_tasks(raw)?;
        let total: i64 =
            conn.query_row("SELECT COUNT(*) FROM tasks", params![], |row| row.get(0))?;
        let omitted = total - visible.len() as i64;
        Ok((visible, omitted))
    }

    /// The last `limit` tasks, still ordered by id ascending.
    pub fn recent(&self, limit: i64) -> Result<Vec<Task>, TaskStoreError> {
        let conn = self.lock()?;
        let mut stmt =
            conn.prepare("SELECT id, title, status FROM tasks ORDER BY id DESC LIMIT ?")?;
        let raw = stmt
            .query_map(params![limit], schema::raw_row)?
            .collect::<Result<Vec<_>, _>>()?;
        let mut tasks = schema::to_tasks(raw)?;
        tasks.reverse();
        Ok(tasks)
    }

    /// Non-done tasks in id order as `#id [status] title`, or `none`.
    pub fn summary(&self) -> Result<String, TaskStoreError> {
        let conn = self.lock()?;
        let mut stmt =
            conn.prepare("SELECT id, title, status FROM tasks WHERE status!='done' ORDER BY id")?;
        let raw = stmt
            .query_map(params![], schema::raw_row)?
            .collect::<Result<Vec<_>, _>>()?;
        let tasks = schema::to_tasks(raw)?;
        if tasks.is_empty() {
            return Ok("none".to_string());
        }
        Ok(tasks
            .iter()
            .map(|task| format!("#{} [{}] {}", task.id, task.status.as_str(), task.title))
            .collect::<Vec<_>>()
            .join("\n"))
    }
}
