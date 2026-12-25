//! VFS `files` CRUD (path/content/revision), with redaction and optional sealing.

use rusqlite::{params, OptionalExtension, Row};

use super::error::MemoryError;
use super::schema;
use super::store::SqliteMemoryStore;
use super::types::{FileRecord, CHECKPOINT_VFS_PATH, MAX_FILE_CONTENT_CHARS, MAX_FILE_PATH_CHARS};

type FileRow = (String, String, i64, f64);

fn raw_file(row: &Row<'_>) -> rusqlite::Result<FileRow> {
    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
}

impl SqliteMemoryStore {
    /// Write a VFS file (redacting secret patterns in `content`) and bump its
    /// revision on conflict.
    pub fn put_file(&self, path: &str, content: &str) -> Result<FileRecord, MemoryError> {
        self.write_file(path, content, true)
    }

    /// Read a VFS file by exact path.
    pub fn get_file(&self, path: &str) -> Result<Option<FileRecord>, MemoryError> {
        self.read_file(path)
    }

    /// Delete a VFS file; returns whether a row was removed.
    pub fn delete_file(&self, path: &str) -> Result<bool, MemoryError> {
        let conn = self.lock()?;
        Ok(conn.execute("DELETE FROM files WHERE path = ?1", params![path])? > 0)
    }

    /// List VFS files whose path starts with `prefix` (empty prefix lists all),
    /// ordered by path. The reserved internal checkpoint file is hidden.
    pub fn list_files(&self, prefix: &str) -> Result<Vec<FileRecord>, MemoryError> {
        let rows = {
            let conn = self.lock()?;
            let mut stmt = conn.prepare(
                "SELECT path, content, revision, updated_at FROM files \
                 WHERE substr(path, 1, ?1) = ?2 ORDER BY path ASC",
            )?;
            let plen = Self::char_len_i64(prefix);
            let rows = stmt
                .query_map(params![plen, prefix], raw_file)?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };
        let mut files = Vec::new();
        for row in rows {
            if row.0.ends_with(CHECKPOINT_VFS_PATH) {
                continue;
            }
            files.push(self.decode_file(row)?);
        }
        Ok(files)
    }

    pub(super) fn write_file(
        &self,
        path: &str,
        content: &str,
        redact: bool,
    ) -> Result<FileRecord, MemoryError> {
        Self::require_non_empty("file path", path, MAX_FILE_PATH_CHARS)?;
        let content = if redact {
            self.redact(content)
        } else {
            content.to_string()
        };
        Self::check_len("file content", &content, MAX_FILE_CONTENT_CHARS)?;
        let sealed = self.seal_text(&content)?;
        let now = schema::now_secs();
        let (revision, updated_at) = {
            let conn = self.lock()?;
            conn.query_row(
                "INSERT INTO files (path, content, revision, updated_at) \
                 VALUES (?1, ?2, 1, ?3) \
                 ON CONFLICT(path) DO UPDATE SET content=excluded.content, \
                     revision=files.revision + 1, updated_at=excluded.updated_at \
                 RETURNING revision, updated_at",
                params![path, sealed, now],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?)),
            )?
        };
        Ok(FileRecord {
            path: path.to_string(),
            content,
            revision: u64::try_from(revision).unwrap_or(0),
            updated_at,
        })
    }

    pub(super) fn read_file(&self, path: &str) -> Result<Option<FileRecord>, MemoryError> {
        let raw = {
            let conn = self.lock()?;
            conn.query_row(
                "SELECT path, content, revision, updated_at FROM files WHERE path = ?1",
                params![path],
                raw_file,
            )
            .optional()?
        };
        raw.map(|row| self.decode_file(row)).transpose()
    }

    fn decode_file(&self, row: FileRow) -> Result<FileRecord, MemoryError> {
        let (path, content, revision, updated_at) = row;
        Ok(FileRecord {
            path,
            content: self.open_text(&content)?,
            revision: u64::try_from(revision).unwrap_or(0),
            updated_at,
        })
    }
}
