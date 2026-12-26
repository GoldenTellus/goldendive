//! Desktop settings bridge for local redacted trace storage
//! (`state_dir/traces/traces*.jsonl`). Read-only: bounded metadata scan and a
//! bounded tail of the active trace file, redacted through `gd-trace`.

pub mod commands;
#[cfg(test)]
mod tests;

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use gd_platform::StatePaths;
use gd_trace::{redact_value, TraceEvent};
use serde::Serialize;
use serde_json::Value;

pub use commands::traces_settings_get;

pub const MAX_TAIL_BYTES: u64 = 256 * 1024;
pub const MAX_RECENT_EVENTS: usize = 100;
pub const MAX_FILES: usize = 16;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TraceFileView {
    pub name: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TraceEventView {
    pub ts: u64,
    pub run_id: String,
    pub seq: u64,
    pub kind: String,
    pub data: Value,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TraceSettingsView {
    pub dir: String,
    pub exists: bool,
    /// ok | missing | invalid | unavailable
    pub state: String,
    pub files: Vec<TraceFileView>,
    pub total_bytes: u64,
    pub events: Vec<TraceEventView>,
    pub truncated: bool,
    pub error: Option<String>,
}

pub struct TraceSettingsService {
    dir: Option<PathBuf>,
}

impl TraceSettingsService {
    pub fn from_environment() -> Self {
        let dir = StatePaths::current().map(|paths| paths.state_dir.join("traces"));
        Self { dir }
    }

    pub fn with_dir(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: Some(dir.into()),
        }
    }

    pub fn view(&self, limit: Option<u32>) -> TraceSettingsView {
        let Some(dir) = self.dir.as_ref() else {
            return self.unavailable(
                "",
                "cannot resolve the per-user state directory (HOME is not set)",
            );
        };
        let display = dir.display().to_string();
        match std::fs::symlink_metadata(dir) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return self.missing(&display);
            }
            Err(error) => return self.invalid(&display, format!("inspect trace dir: {error}")),
            Ok(meta) if meta.file_type().is_symlink() => {
                return self.invalid(&display, "trace directory must not be a symlink".into());
            }
            Ok(meta) if !meta.is_dir() => {
                return self.invalid(&display, "trace path is not a directory".into());
            }
            Ok(_) => {}
        }
        let (files, total_bytes) = match self.list_files(dir) {
            Ok(result) => result,
            Err(error) => return self.invalid(&display, error),
        };
        let limit = (limit.unwrap_or(50) as usize).clamp(1, MAX_RECENT_EVENTS);
        let (events, truncated, read_error) = read_tail_events(dir, limit);
        if let Some(error) = read_error {
            return self.invalid_with_files(&display, files, total_bytes, error);
        }
        TraceSettingsView {
            dir: display,
            exists: true,
            state: "ok".into(),
            files,
            total_bytes,
            events,
            truncated,
            error: None,
        }
    }

    fn list_files(&self, dir: &Path) -> Result<(Vec<TraceFileView>, u64), String> {
        let entries = std::fs::read_dir(dir).map_err(|error| format!("read trace dir: {error}"))?;
        let mut files = Vec::new();
        let mut total = 0u64;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !is_trace_file_name(&name) {
                continue;
            }
            let meta = match std::fs::symlink_metadata(entry.path()) {
                Ok(meta) => meta,
                Err(_) => continue,
            };
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(format!("trace path {name} must be a regular file"));
            }
            let size = meta.len();
            total = total.saturating_add(size);
            files.push(TraceFileView {
                name,
                size_bytes: size,
            });
            if files.len() >= MAX_FILES {
                break;
            }
        }
        files.sort_by(|a, b| a.name.cmp(&b.name));
        Ok((files, total))
    }

    fn missing(&self, dir: &str) -> TraceSettingsView {
        TraceSettingsView {
            dir: dir.to_string(),
            exists: false,
            state: "missing".into(),
            files: Vec::new(),
            total_bytes: 0,
            events: Vec::new(),
            truncated: false,
            error: None,
        }
    }

    fn invalid(&self, dir: &str, error: String) -> TraceSettingsView {
        self.invalid_with_files(dir, Vec::new(), 0, error)
    }

    fn invalid_with_files(
        &self,
        dir: &str,
        files: Vec<TraceFileView>,
        total_bytes: u64,
        error: String,
    ) -> TraceSettingsView {
        TraceSettingsView {
            dir: dir.to_string(),
            exists: true,
            state: "invalid".into(),
            files,
            total_bytes,
            events: Vec::new(),
            truncated: false,
            error: Some(error),
        }
    }

    fn unavailable(&self, dir: &str, error: &str) -> TraceSettingsView {
        TraceSettingsView {
            dir: dir.to_string(),
            exists: false,
            state: "unavailable".into(),
            files: Vec::new(),
            total_bytes: 0,
            events: Vec::new(),
            truncated: false,
            error: Some(error.to_string()),
        }
    }
}

fn is_trace_file_name(name: &str) -> bool {
    if name == "traces.jsonl" {
        return true;
    }
    let Some(rest) = name
        .strip_prefix("traces.")
        .and_then(|v| v.strip_suffix(".jsonl"))
    else {
        return false;
    };
    !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit())
}

/// Read at most the last `MAX_TAIL_BYTES` of `traces.jsonl` and return up to
/// `limit` newest events (redacted). Never reads a full huge trace file.
fn read_tail_events(dir: &Path, limit: usize) -> (Vec<TraceEventView>, bool, Option<String>) {
    let active = dir.join("traces.jsonl");
    let meta = match std::fs::symlink_metadata(&active) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (Vec::new(), false, None);
        }
        Err(error) => {
            return (
                Vec::new(),
                false,
                Some(format!("inspect traces.jsonl: {error}")),
            )
        }
    };
    if meta.file_type().is_symlink() || !meta.is_file() {
        return (
            Vec::new(),
            false,
            Some("trace path traces.jsonl must be a regular file".into()),
        );
    }
    let size = meta.len();
    let mut file = match std::fs::File::open(&active) {
        Ok(file) => file,
        Err(error) => {
            return (
                Vec::new(),
                false,
                Some(format!("open traces.jsonl: {error}")),
            )
        }
    };
    let truncated = size > MAX_TAIL_BYTES;
    let start = size.saturating_sub(MAX_TAIL_BYTES);
    if start > 0 && file.seek(SeekFrom::Start(start)).is_err() {
        return (
            Vec::new(),
            truncated,
            Some("seek traces.jsonl failed".into()),
        );
    }
    let mut bytes = Vec::new();
    if let Err(error) = file.take(MAX_TAIL_BYTES).read_to_end(&mut bytes) {
        return (
            Vec::new(),
            truncated,
            Some(format!("read traces.jsonl: {error}")),
        );
    }
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    if truncated && !lines.is_empty() {
        // First line may be a partial JSON record from the tail boundary.
        lines.remove(0);
    }
    let mut events = Vec::new();
    for line in lines.into_iter().rev().take(limit * 2) {
        if let Ok(event) = serde_json::from_str::<TraceEvent>(line) {
            let redacted = event.redacted();
            events.push(TraceEventView {
                ts: redacted.ts,
                run_id: redacted.run_id,
                seq: redacted.seq,
                kind: redacted.kind,
                data: redact_value(&redacted.data),
            });
            if events.len() >= limit {
                break;
            }
        }
    }
    events.reverse();
    (events, truncated, None)
}
