//! History item append/read/scope queries on `history_items`.

use rusqlite::{params, OptionalExtension, Row};

use super::error::MemoryError;
use super::schema;
use super::store::SqliteMemoryStore;
use super::types::{
    HistoryItemRecord, MAX_BLOB_ID_CHARS, MAX_RECEIPT_CHARS, MAX_ROLE_CHARS, MAX_SCOPE_KEY_CHARS,
    MAX_SUMMARY_CHARS,
};

type HistoryRow = (
    i64,
    f64,
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    String,
    i64,
    f64,
);

const SELECT_COLUMNS: &str = "step_id, ts, role, summary, frame_blob_id, audio_blob_id, \
                              receipt, scope_key, logical_step, archived_at";

fn raw_history(row: &Row<'_>) -> rusqlite::Result<HistoryRow> {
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
        row.get(9)?,
    ))
}

impl SqliteMemoryStore {
    /// Append a history item and return its auto-assigned `step_id`.
    ///
    /// `summary` and `receipt` are redacted before storage; optional blob ids
    /// reference `history_blobs` rows (they are not inserted automatically).
    #[allow(clippy::too_many_arguments)]
    pub fn append_history(
        &self,
        role: &str,
        summary: &str,
        receipt: Option<&str>,
        scope_key: &str,
        logical_step: i64,
        frame_blob_id: Option<&str>,
        audio_blob_id: Option<&str>,
    ) -> Result<i64, MemoryError> {
        Self::require_non_empty("role", role, MAX_ROLE_CHARS)?;
        Self::check_len("scope_key", scope_key, MAX_SCOPE_KEY_CHARS)?;
        let summary = self.redact(summary);
        Self::check_len("summary", &summary, MAX_SUMMARY_CHARS)?;
        let receipt = self.redact(receipt.unwrap_or(""));
        Self::check_len("receipt", &receipt, MAX_RECEIPT_CHARS)?;
        let frame = frame_blob_id.filter(|id| !id.is_empty());
        if let Some(id) = frame {
            Self::check_len("frame_blob_id", id, MAX_BLOB_ID_CHARS)?;
        }
        let audio = audio_blob_id.filter(|id| !id.is_empty());
        if let Some(id) = audio {
            Self::check_len("audio_blob_id", id, MAX_BLOB_ID_CHARS)?;
        }
        let sealed_summary = self.seal_text(&summary)?;
        let now = schema::now_secs();
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO history_items \
             (ts, role, summary, frame_blob_id, audio_blob_id, receipt, scope_key, logical_step, archived_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![now, role, sealed_summary, frame, audio, receipt, scope_key, logical_step, now],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Read one history item by `step_id`.
    pub fn history_item(&self, step_id: i64) -> Result<Option<HistoryItemRecord>, MemoryError> {
        let raw = {
            let conn = self.lock()?;
            let sql = format!("SELECT {SELECT_COLUMNS} FROM history_items WHERE step_id = ?1");
            conn.query_row(&sql, params![step_id], raw_history)
                .optional()?
        };
        raw.map(|row| self.decode_history(row)).transpose()
    }

    /// Return up to `limit` history items in chronological order. When
    /// `scope_key` is `Some(prefix)`, only rows for that scope (or rows with
    /// empty scope whose blob ids start with `prefix`) are returned. `limit ==
    /// 0` returns no rows.
    pub fn history(
        &self,
        scope_key: Option<&str>,
        limit: usize,
    ) -> Result<Vec<HistoryItemRecord>, MemoryError> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = {
            let conn = self.lock()?;
            let rows = match scope_key.filter(|scope| !scope.is_empty()) {
                Some(scope) => {
                    let sql = format!(
                        "SELECT {SELECT_COLUMNS} FROM history_items \
                         WHERE scope_key = ?1 OR (scope_key = '' AND ( \
                             (frame_blob_id IS NOT NULL AND substr(frame_blob_id, 1, ?2) = ?3) OR \
                             (audio_blob_id IS NOT NULL AND substr(audio_blob_id, 1, ?2) = ?3))) \
                         ORDER BY CASE WHEN logical_step > 0 THEN logical_step ELSE step_id END DESC, \
                                  archived_at DESC, step_id DESC LIMIT ?4"
                    );
                    let mut stmt = conn.prepare(&sql)?;
                    let plen = Self::char_len_i64(scope);
                    let rows = stmt
                        .query_map(params![scope, plen, scope, limit_i64], raw_history)?
                        .collect::<Result<Vec<_>, _>>()?;
                    rows
                }
                None => {
                    let sql = format!(
                        "SELECT {SELECT_COLUMNS} FROM history_items \
                         ORDER BY archived_at DESC, step_id DESC LIMIT ?1"
                    );
                    let mut stmt = conn.prepare(&sql)?;
                    let rows = stmt
                        .query_map(params![limit_i64], raw_history)?
                        .collect::<Result<Vec<_>, _>>()?;
                    rows
                }
            };
            rows
        };
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(self.decode_history(row)?);
        }
        items.reverse();
        Ok(items)
    }

    fn decode_history(&self, row: HistoryRow) -> Result<HistoryItemRecord, MemoryError> {
        let (
            step_id,
            ts,
            role,
            summary,
            frame_blob_id,
            audio_blob_id,
            receipt,
            scope_key,
            logical_step,
            archived_at,
        ) = row;
        Ok(HistoryItemRecord {
            step_id,
            ts,
            role,
            summary: self.open_text(&summary)?,
            receipt,
            scope_key,
            logical_step,
            archived_at,
            frame_blob_id,
            audio_blob_id,
        })
    }
}
