//! `core.files`: list/rename/read_pdf with guarded home-relative paths.
use std::fs;
use std::io;
use std::path::Path;

use serde_json::{json, Map, Value};

use super::args::{action_arg, check_keys, require_object, required_str};
use super::error::{backend_error, invalid, not_found, permission_denied, readback_failed};
use super::paths::MAX_PATH_CHARS;
use super::{result_value, CoreToolsExecutor};
use crate::registry::ToolError;

const ACTION_ID: &str = "core.files";
const MAX_LIST_ENTRIES: usize = 200;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum EntryKind {
    File,
    Dir,
    Symlink,
    Other,
}

impl EntryKind {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Dir => "dir",
            Self::Symlink => "symlink",
            Self::Other => "other",
        }
    }
}

pub(crate) fn kind_of(meta: &fs::Metadata) -> EntryKind {
    if meta.file_type().is_symlink() {
        EntryKind::Symlink
    } else if meta.is_dir() {
        EntryKind::Dir
    } else if meta.is_file() {
        EntryKind::File
    } else {
        EntryKind::Other
    }
}

pub(crate) fn execute(exec: &CoreToolsExecutor, input: &Value) -> Result<Value, ToolError> {
    let input = require_object(input)?;
    let action = action_arg(input, &["list", "rename", "read_pdf"], None)?;
    match action {
        "list" => {
            check_keys(input, &["action", "path"])?;
            list(exec, input)
        }
        "rename" => {
            check_keys(input, &["action", "renames"])?;
            super::files_rename::rename(exec, input)
        }
        "read_pdf" => {
            check_keys(input, &["action", "path"])?;
            let raw = required_str(input, "path", MAX_PATH_CHARS)?;
            super::pdf::read_pdf(exec, raw)
        }
        _ => unreachable!("action_arg restricts values"),
    }
}

fn list(exec: &CoreToolsExecutor, input: &Map<String, Value>) -> Result<Value, ToolError> {
    let raw = required_str(input, "path", MAX_PATH_CHARS)?;
    let resolved = exec.paths().resolve_existing(raw)?;
    let meta = fs::metadata(&resolved.path).map_err(|error| map_fs(error, "list"))?;
    if !meta.is_dir() {
        return Err(invalid("input.path: expected a directory"));
    }
    let (entries, truncated) = read_entries(&resolved.path)?;
    let directory_exists = fs::metadata(&resolved.path).is_ok_and(|meta| meta.is_dir());
    if !directory_exists {
        return Err(readback_failed(
            "list readback failed: directory disappeared",
        ));
    }
    let count = entries.len();
    let mut value = result_value(
        ACTION_ID,
        "files",
        "list",
        format!("listed {count} entry(ies)"),
        json!({
            "directory_exists": directory_exists,
            "count": count,
            "truncated": truncated,
            "verified": true,
        }),
    );
    value["path"] = json!(raw);
    value["resolved_path"] = json!(resolved.path.to_string_lossy());
    value["entries"] = Value::Array(entries);
    value["count"] = json!(count);
    value["truncated"] = json!(truncated);
    Ok(value)
}

fn read_entries(dir: &Path) -> Result<(Vec<Value>, bool), ToolError> {
    let reader = fs::read_dir(dir).map_err(|error| map_fs(error, "list"))?;
    let mut entries = Vec::new();
    let mut truncated = false;
    for item in reader {
        if entries.len() >= MAX_LIST_ENTRIES {
            truncated = true;
            break;
        }
        let entry = item.map_err(|error| map_fs(error, "list"))?;
        let meta = match fs::symlink_metadata(entry.path()) {
            Ok(meta) => meta,
            Err(_) => continue,
        };
        let kind = kind_of(&meta);
        let mut object = json!({
            "name": entry.file_name().to_string_lossy(),
            "kind": kind.name(),
        });
        if kind == EntryKind::File {
            object["size_bytes"] = json!(meta.len());
        }
        entries.push(object);
    }
    entries.sort_by(|left, right| {
        let left = left["name"].as_str().unwrap_or_default();
        let right = right["name"].as_str().unwrap_or_default();
        left.cmp(right)
    });
    Ok((entries, truncated))
}

pub(crate) fn map_fs(error: io::Error, context: &str) -> ToolError {
    match error.kind() {
        io::ErrorKind::NotFound => not_found(format!("{context}: path not found")),
        io::ErrorKind::PermissionDenied => {
            permission_denied(format!("{context}: permission denied"))
        }
        _ => backend_error(format!("{context}: {error}")),
    }
}
