//! Public limits and schema constants for fastbrain memory.

/// The four upstream fastbrain SQLite tables.
pub const TABLES: [&str; 4] = ["tasks", "files", "history_items", "history_blobs"];

/// Upstream per-blob hard cap (8 MiB).
pub const MAX_BLOB_BYTES: usize = 8 * 1024 * 1024;
/// Default TTL (7 days), matching scope E-05 / F-05.
pub const DEFAULT_TTL_DAYS: u32 = 7;
/// Default total managed payload quota (256 MiB).
pub const DEFAULT_MAX_BYTES: u64 = 256 * 1024 * 1024;

pub const MAX_TASK_ID_CHARS: usize = 256;
pub const MAX_TITLE_CHARS: usize = 1024;
pub const MAX_STATUS_CHARS: usize = 64;
pub const MAX_META_JSON_CHARS: usize = 32_768;
pub const MAX_FILE_PATH_CHARS: usize = 1024;
pub const MAX_FILE_CONTENT_CHARS: usize = 32_768;
pub const MAX_ROLE_CHARS: usize = 64;
pub const MAX_SUMMARY_CHARS: usize = 8192;
pub const MAX_RECEIPT_CHARS: usize = 4096;
pub const MAX_SCOPE_KEY_CHARS: usize = 512;
pub const MAX_BLOB_ID_CHARS: usize = 512;
pub const MAX_BLOB_KIND_CHARS: usize = 32;
pub const MAX_BLOB_MIME_CHARS: usize = 128;

/// Reserved VFS path suffix for the internal checkpoint file.
pub const CHECKPOINT_VFS_PATH: &str = "vfs/.checkpoint.json";
pub const CHECKPOINT_VERSION: u32 = 1;
