//! Error type for fastbrain memory.

use std::fmt;
use std::path::PathBuf;

/// Errors from opening or using [`crate::memory::SqliteMemoryStore`].
#[derive(Debug)]
pub enum MemoryError {
    /// The database path (or its immediate parent) is a symlink.
    Symlink(PathBuf),
    /// A previous panic poisoned the connection mutex.
    Poisoned,
    /// A required field was empty.
    EmptyField(&'static str),
    /// A field exceeded its safe bound.
    FieldTooLarge {
        field: &'static str,
        len: usize,
        max: usize,
    },
    /// A field value was invalid.
    InvalidField(&'static str),
    /// A blob exceeds the 8 MiB cap.
    BlobTooLarge(usize),
    /// The configured cipher failed.
    Cipher(String),
    /// Data was sealed with a different cipher name/version.
    CipherMismatch { stored: String, current: String },
    /// Stored task metadata was not valid JSON.
    InvalidJson(String),
    /// Stored checkpoint payload was missing or unsupported.
    InvalidCheckpoint(String),
    /// Filesystem failure while preparing the database path.
    Io(std::io::Error),
    /// SQLite failure.
    Sqlite(rusqlite::Error),
}

impl fmt::Display for MemoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Symlink(path) => write!(
                f,
                "memory db path must not be a symlink: {}",
                path.display()
            ),
            Self::Poisoned => write!(f, "memory store lock poisoned"),
            Self::EmptyField(field) => write!(f, "memory field must not be empty: {field}"),
            Self::FieldTooLarge { field, len, max } => {
                write!(f, "memory field {field} is too large: {len} chars > {max}")
            }
            Self::InvalidField(field) => write!(f, "invalid memory field: {field}"),
            Self::BlobTooLarge(size) => write!(
                f,
                "memory blob is too large: {size} bytes > {} bytes",
                crate::memory::types::MAX_BLOB_BYTES
            ),
            Self::Cipher(message) => write!(f, "memory cipher error: {message}"),
            Self::CipherMismatch { stored, current } => {
                write!(
                    f,
                    "memory cipher mismatch: stored {stored}, opened with {current}"
                )
            }
            Self::InvalidJson(message) => write!(f, "invalid memory JSON: {message}"),
            Self::InvalidCheckpoint(message) => write!(f, "invalid memory checkpoint: {message}"),
            Self::Io(err) => write!(f, "memory store I/O error: {err}"),
            Self::Sqlite(err) => write!(f, "memory store SQLite error: {err}"),
        }
    }
}

impl std::error::Error for MemoryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Sqlite(err) => Some(err),
            _ => None,
        }
    }
}

impl From<std::io::Error> for MemoryError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<rusqlite::Error> for MemoryError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Sqlite(err)
    }
}
