//! SQLite fastbrain memory store: connection setup and shared helpers.

use std::fmt;
use std::path::Path;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use rusqlite::Connection;

use super::cipher::{self, MemoryCipher};
use super::dbpath;
use super::error::MemoryError;
use super::redact::MemoryRedactor;
use super::schema;
use super::types::MemoryBudget;

/// Thread-safe SQLite-backed fastbrain cold memory (`tasks`, `files`,
/// `history_items`, `history_blobs`).
///
/// Semantic port of StarDive `src/freefall/skydive/context.py`
/// (`starixs/StarDive@4ac750f3`, scope E-05/F-05, inventory SD-16/SD-20).
pub struct SqliteMemoryStore {
    pub(super) db: Mutex<Connection>,
    pub(super) budget: MemoryBudget,
    pub(super) redactor: MemoryRedactor,
    pub(super) cipher: Option<Arc<dyn MemoryCipher>>,
    pub(super) in_memory: bool,
    pub(super) blob_seq: AtomicU64,
}

impl fmt::Debug for SqliteMemoryStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SqliteMemoryStore")
            .field("budget", &self.budget)
            .field("in_memory", &self.in_memory)
            .field("cipher", &self.cipher.as_ref().map(|c| c.name()))
            .finish_non_exhaustive()
    }
}

impl SqliteMemoryStore {
    /// Open a file database (or `":memory:"` for an ephemeral store). File DBs
    /// refuse symlinks (path and immediate parent) and use 0700 parents / 0600
    /// file permissions on Unix, WAL mode, a ~16 MiB journal limit and 5s busy
    /// timeout.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, MemoryError> {
        let path = path.as_ref();
        let in_memory = path == Path::new(":memory:");
        let conn = if in_memory {
            Connection::open_in_memory()?
        } else {
            dbpath::prepare(path)?;
            Connection::open(path)?
        };
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA journal_size_limit=16777216;")?;
        schema::init(&conn)?;
        if !in_memory {
            dbpath::tighten(path)?;
        }
        Ok(Self {
            db: Mutex::new(conn),
            budget: MemoryBudget::default(),
            redactor: MemoryRedactor::default(),
            cipher: None,
            in_memory,
            blob_seq: AtomicU64::new(1),
        })
    }

    /// Open a private in-memory database.
    pub fn open_in_memory() -> Result<Self, MemoryError> {
        Self::open(":memory:")
    }

    /// Override TTL/quota limits (small budgets are useful for tests).
    pub fn with_limits(mut self, budget: MemoryBudget) -> Self {
        self.budget = budget;
        self
    }

    /// Replace the text redactor with custom keyword rules.
    pub fn with_redactor(mut self, redactor: MemoryRedactor) -> Self {
        self.redactor = redactor;
        self
    }

    /// Enable encryption-at-rest for blob payloads and stored text fields.
    pub fn with_cipher<C: MemoryCipher + 'static>(mut self, cipher: C) -> Self {
        self.cipher = Some(Arc::new(cipher));
        self
    }

    /// Current TTL/quota policy.
    pub fn budget(&self) -> MemoryBudget {
        self.budget
    }

    /// Close the SQLite connection.
    pub fn close(self) -> Result<(), MemoryError> {
        let conn = self.db.into_inner().map_err(|_| MemoryError::Poisoned)?;
        conn.close().map_err(|(_, err)| MemoryError::Sqlite(err))
    }

    pub(super) fn lock(&self) -> Result<MutexGuard<'_, Connection>, MemoryError> {
        self.db.lock().map_err(|_| MemoryError::Poisoned)
    }

    pub(super) fn redact(&self, text: &str) -> String {
        self.redactor.redact(text)
    }

    pub(super) fn seal_bytes(&self, plain: &[u8]) -> Result<Vec<u8>, MemoryError> {
        cipher::seal_bytes(self.cipher.as_ref(), plain)
    }

    pub(super) fn open_bytes(&self, stored: &[u8]) -> Result<Vec<u8>, MemoryError> {
        cipher::open_bytes(self.cipher.as_ref(), stored)
    }

    pub(super) fn seal_text(&self, text: &str) -> Result<String, MemoryError> {
        cipher::seal_text(self.cipher.as_ref(), text)
    }

    pub(super) fn open_text(&self, stored: &str) -> Result<String, MemoryError> {
        cipher::open_text(self.cipher.as_ref(), stored)
    }

    pub(super) fn require_non_empty(
        field: &'static str,
        value: &str,
        max: usize,
    ) -> Result<(), MemoryError> {
        if value.is_empty() {
            return Err(MemoryError::EmptyField(field));
        }
        Self::check_len(field, value, max)
    }

    pub(super) fn check_len(
        field: &'static str,
        value: &str,
        max: usize,
    ) -> Result<(), MemoryError> {
        let len = value.chars().count();
        if len > max {
            return Err(MemoryError::FieldTooLarge { field, len, max });
        }
        Ok(())
    }

    pub(super) fn char_len_i64(value: &str) -> i64 {
        i64::try_from(value.chars().count()).unwrap_or(i64::MAX)
    }
}
