//! TaskStore (SQLite): active / queued / done tasks, notes and history.
//!
//! Ported from StarDive `src/freefall/tasks/__init__.py`
//! (`starixs/StarDive@4ac750f3`, v0.0.22; original Freefall/StarDive authors:
//! Walid Boulanouar, jiangjiangshishi123; Starixs additions under
//! PolyForm-Noncommercial-1.0.0). Scope F-05 / I-01, inventory SD-20.
//!
//! Task ids come from SQLite `AUTOINCREMENT`, so they are never reused and
//! keep counting across sessions/reopens of a file database. An in-memory
//! store starts at 1, matching upstream's store without a brain counter.

mod notes;
mod path;
mod queries;
mod schema;

use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use rusqlite::Connection;
use thiserror::Error;

pub use notes::HistoryRecord;

/// Errors from opening or using a [`TaskStore`].
#[derive(Debug, Error)]
pub enum TaskStoreError {
    /// The database path (or its parent directory) is a symlink.
    #[error("task store path must not be a symlink: {0}")]
    Symlink(std::path::PathBuf),
    /// A previous panic poisoned the connection mutex.
    #[error("task store lock poisoned")]
    Poisoned,
    /// The database holds a status outside active/queued/done.
    #[error("invalid task status in database: {0}")]
    InvalidStatus(String),
    /// Filesystem failure while preparing the database path.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// SQLite failure.
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
}

/// Task lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TaskStatus {
    /// The task currently being worked on.
    Active,
    /// Waiting for its turn.
    Queued,
    /// Finished; kept for history.
    Done,
}

impl TaskStatus {
    /// The status as stored in the `tasks.status` column.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Queued => "queued",
            Self::Done => "done",
        }
    }

    /// Parse a stored status; unknown values yield `None`.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "queued" => Some(Self::Queued),
            "done" => Some(Self::Done),
            _ => None,
        }
    }
}

/// A task row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    /// Stable, never-reused task id.
    pub id: i64,
    /// Human-readable title.
    pub title: String,
    /// Current lifecycle state.
    pub status: TaskStatus,
}

/// Thread-safe SQLite task store with `tasks`, `notes` and `history` tables.
pub struct TaskStore {
    db: Mutex<Connection>,
    session: String,
}

impl std::fmt::Debug for TaskStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TaskStore")
            .field("session", &self.session)
            .finish_non_exhaustive()
    }
}

impl TaskStore {
    /// Open a file database (or `":memory:"`) with an empty session label.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, TaskStoreError> {
        Self::open_with_session(path, "")
    }

    /// Open a private in-memory database.
    pub fn open_in_memory() -> Result<Self, TaskStoreError> {
        Self::open(":memory:")
    }

    /// Open a store whose `history.session` entries carry `session`.
    pub fn open_with_session(
        path: impl AsRef<Path>,
        session: impl Into<String>,
    ) -> Result<Self, TaskStoreError> {
        let path = path.as_ref();
        let conn = if path == Path::new(":memory:") {
            Connection::open_in_memory()?
        } else {
            path::prepare(path)?;
            Connection::open(path)?
        };
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.execute_batch(schema::SCHEMA)?;
        Ok(Self {
            db: Mutex::new(conn),
            session: session.into(),
        })
    }

    /// The session label written to `history.session`.
    pub fn session(&self) -> &str {
        &self.session
    }

    /// Close the underlying SQLite connection.
    pub fn close(self) -> Result<(), TaskStoreError> {
        let conn = self.db.into_inner().map_err(|_| TaskStoreError::Poisoned)?;
        conn.close().map_err(|(_, err)| TaskStoreError::Sqlite(err))
    }

    pub(crate) fn lock(&self) -> Result<MutexGuard<'_, Connection>, TaskStoreError> {
        self.db.lock().map_err(|_| TaskStoreError::Poisoned)
    }
}
