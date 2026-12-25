//! Blob store on `history_blobs`: 8 MiB cap, optional encryption, roundtrip.

use std::sync::atomic::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, OptionalExtension, Row};

use super::error::MemoryError;
use super::schema;
use super::store::SqliteMemoryStore;
use super::types::{
    BlobDims, BlobRecord, MAX_BLOB_BYTES, MAX_BLOB_ID_CHARS, MAX_BLOB_KIND_CHARS,
    MAX_BLOB_MIME_CHARS,
};

type BlobRow = (String, String, String, i64, i64, i64, i64, Vec<u8>, f64);

fn raw_blob(row: &Row<'_>) -> rusqlite::Result<BlobRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
        row.get(7)?,
        row.get(8)?,
    ))
}

impl SqliteMemoryStore {
    /// Insert a blob with a generated unique `blob_id` and return that id.
    /// Rejects payloads larger than [`MAX_BLOB_BYTES`].
    pub fn put_blob(
        &self,
        kind: &str,
        mime: &str,
        dims: BlobDims,
        data: &[u8],
    ) -> Result<String, MemoryError> {
        let seq = self.blob_seq.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let blob_id = format!("{kind}:{}:{nanos:x}:{seq:x}", std::process::id());
        self.put_blob_with_id(&blob_id, kind, mime, dims, data)?;
        Ok(blob_id)
    }

    /// Insert or replace a blob under an explicit id (useful for scoped ids or
    /// deterministic fixtures). Rejects payloads larger than 8 MiB.
    pub fn put_blob_with_id(
        &self,
        blob_id: &str,
        kind: &str,
        mime: &str,
        dims: BlobDims,
        data: &[u8],
    ) -> Result<(), MemoryError> {
        Self::require_non_empty("blob_id", blob_id, MAX_BLOB_ID_CHARS)?;
        Self::require_non_empty("blob kind", kind, MAX_BLOB_KIND_CHARS)?;
        Self::require_non_empty("blob mime", mime, MAX_BLOB_MIME_CHARS)?;
        if data.len() > MAX_BLOB_BYTES {
            return Err(MemoryError::BlobTooLarge(data.len()));
        }
        let stored = self.seal_bytes(data)?;
        let now = schema::now_secs();
        let conn = self.lock()?;
        conn.execute(
            "INSERT OR REPLACE INTO history_blobs \
             (blob_id, kind, mime, width, height, src_width, src_height, data, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                blob_id,
                kind,
                mime,
                i64::from(dims.width),
                i64::from(dims.height),
                i64::from(dims.src_width),
                i64::from(dims.src_height),
                stored,
                now
            ],
        )?;
        Ok(())
    }

    /// Read a blob and decrypt its payload; `None` when the id is unknown.
    pub fn get_blob(&self, blob_id: &str) -> Result<Option<BlobRecord>, MemoryError> {
        let raw = {
            let conn = self.lock()?;
            conn.query_row(
                "SELECT blob_id, kind, mime, width, height, src_width, src_height, data, created_at \
                 FROM history_blobs WHERE blob_id = ?1",
                params![blob_id],
                raw_blob,
            )
            .optional()?
        };
        let Some((blob_id, kind, mime, width, height, src_width, src_height, data, created_at)) =
            raw
        else {
            return Ok(None);
        };
        Ok(Some(BlobRecord {
            blob_id,
            kind,
            mime,
            dims: BlobDims {
                width: u32::try_from(width).unwrap_or(0),
                height: u32::try_from(height).unwrap_or(0),
                src_width: u32::try_from(src_width).unwrap_or(0),
                src_height: u32::try_from(src_height).unwrap_or(0),
            },
            data: self.open_bytes(&data)?,
            created_at,
        }))
    }
}
