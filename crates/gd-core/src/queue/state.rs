use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::{
    sort_slots, Clock, Holder, HostProbe, QueueKind, QueueSlot, RecoveryReport, SlotState,
    HOLDER_FILE, MAX_STATE_BYTES, STATE_FILE,
};
use crate::executor::{CoreError, CoreResult};
use crate::policy::CancelToken;

pub(super) const STATE_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
pub(super) struct PersistedState {
    pub(super) version: u32,
    pub(super) kind: QueueKind,
    pub(super) next_seq: i64,
    pub(super) front_seq: i64,
    pub(super) slots: Vec<QueueSlot>,
}

pub(super) struct Inner {
    pub(super) dir: PathBuf,
    pub(super) kind: QueueKind,
    pub(super) capacity: usize,
    pub(super) ttl_ms: u64,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) probe: Arc<dyn HostProbe>,
    pub(super) next_seq: i64,
    pub(super) front_seq: i64,
    pub(super) slots: Vec<QueueSlot>,
    pub(super) tokens: HashMap<String, Arc<CancelToken>>,
    pub(super) steer_notes: HashMap<String, String>,
    pub(super) recovery: RecoveryReport,
}

pub(super) fn corrupt(message: impl Into<String>) -> CoreError {
    CoreError::new("queue_corrupt", message)
}

pub(super) fn io_err(err: std::io::Error) -> CoreError {
    CoreError::new("io", format!("queue storage error: {err}"))
}

pub(super) fn read_limited(path: &Path) -> CoreResult<Option<String>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(corrupt(format!(
                    "queue path {} is not a regular file",
                    path.display()
                )));
            }
            if meta.len() > MAX_STATE_BYTES {
                return Err(corrupt(format!(
                    "queue file {} exceeds {MAX_STATE_BYTES} bytes",
                    path.display()
                )));
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(io_err(err)),
    }
    let bytes = fs::read(path).map_err(io_err)?;
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| corrupt("queue file is not valid UTF-8"))
}

pub(super) fn write_private(path: &Path, contents: &str) -> CoreResult<()> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path).map_err(io_err)?;
    file.write_all(contents.as_bytes()).map_err(io_err)?;
    let _ = file.sync_all();
    Ok(())
}

pub(super) fn replace_private(dir: &Path, name: &str, contents: &str) -> CoreResult<()> {
    let tmp = dir.join(format!("{name}.tmp.{}", std::process::id()));
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&tmp).map_err(io_err)?;
    file.write_all(contents.as_bytes()).map_err(io_err)?;
    let _ = file.sync_all();
    drop(file);
    let target = dir.join(name);
    #[cfg(windows)]
    {
        if target.exists() {
            let _ = fs::remove_file(&target);
        }
    }
    fs::rename(&tmp, &target).map_err(|err| {
        let _ = fs::remove_file(&tmp);
        io_err(err)
    })
}

pub(super) fn holder_path(dir: &Path) -> PathBuf {
    dir.join(HOLDER_FILE)
}

pub(super) fn read_holder(dir: &Path) -> CoreResult<Option<Holder>> {
    let Some(text) = read_limited(&holder_path(dir))? else {
        return Ok(None);
    };
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|_| corrupt("holder.lock is not valid JSON"))
}

pub(super) fn persist(inner: &Inner) -> CoreResult<()> {
    let state = PersistedState {
        version: STATE_VERSION,
        kind: inner.kind,
        next_seq: inner.next_seq,
        front_seq: inner.front_seq,
        slots: inner.slots.clone(),
    };
    let text = serde_json::to_string(&state)
        .map_err(|err| corrupt(format!("cannot serialize queue state: {err}")))?;
    replace_private(&inner.dir, STATE_FILE, &text)
}

impl Inner {
    pub(super) fn prune_expired(&mut self, now_ms: u64) -> usize {
        let before = self.slots.len();
        self.slots.retain(|slot| {
            slot.state != SlotState::Queued
                || now_ms.saturating_sub(slot.created_at_ms) <= self.ttl_ms
        });
        before - self.slots.len()
    }

    pub(super) fn next_queued(&self) -> Option<QueueSlot> {
        let mut waiting: Vec<QueueSlot> = self
            .slots
            .iter()
            .filter(|slot| slot.is_waiting())
            .cloned()
            .collect();
        sort_slots(&mut waiting);
        waiting.into_iter().next()
    }

    pub(super) fn token(&mut self, slot_id: &str) -> Arc<CancelToken> {
        self.tokens
            .entry(slot_id.to_string())
            .or_insert_with(|| Arc::new(CancelToken::new()))
            .clone()
    }
}
