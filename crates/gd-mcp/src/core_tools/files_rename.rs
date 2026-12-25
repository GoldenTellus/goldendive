//! `core.files` `rename`: validate every pair, rename real files, read back.
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::PathBuf;

use serde_json::{json, Map, Value};

use super::error::{backend_error, invalid, not_found, permission_denied, readback_failed};
use super::files::{kind_of, map_fs, EntryKind};
use super::paths::ResolvedPath;
use super::{result_value, CoreToolsExecutor};
use crate::registry::ToolError;

const ACTION_ID: &str = "core.files";
const MAX_RENAMES: usize = 50;

struct RenamePlan {
    from: ResolvedPath,
    to: PathBuf,
    from_raw: String,
    to_raw: String,
    kind: EntryKind,
}

pub(crate) fn rename(
    exec: &CoreToolsExecutor,
    input: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let value = input
        .get("renames")
        .ok_or_else(|| invalid("input.renames: required"))?;
    let items = value
        .as_array()
        .filter(|items| !items.is_empty())
        .ok_or_else(|| invalid("input.renames: expected a non-empty array"))?;
    if items.len() > MAX_RENAMES {
        return Err(invalid(format!(
            "input.renames: at most {MAX_RENAMES} entries are allowed"
        )));
    }
    let mut plans = Vec::with_capacity(items.len());
    let mut destinations = HashSet::new();
    let mut sources = HashSet::new();
    for (index, item) in items.iter().enumerate() {
        let object = rename_entry(item, index)?;
        let from_raw = entry_path(object, index, "from")?;
        let to_raw = entry_path(object, index, "to")?;
        let from = exec.paths().resolve_existing(from_raw)?;
        let to = exec
            .paths()
            .resolve_destination(to_raw, from.root.as_deref())?;
        if from.path == to {
            return Err(invalid(format!(
                "input.renames[{index}]: source and destination are identical"
            )));
        }
        match fs::symlink_metadata(&to) {
            Ok(_) => {
                return Err(invalid(format!(
                    "input.renames[{index}].to: destination already exists"
                )))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(map_fs(error, "rename")),
        }
        if !sources.insert(from.path.clone()) {
            return Err(invalid(format!(
                "input.renames[{index}]: duplicate source path"
            )));
        }
        if !destinations.insert(to.clone()) {
            return Err(invalid(format!(
                "input.renames[{index}]: duplicate destination path"
            )));
        }
        let meta = fs::symlink_metadata(&from.path).map_err(|error| map_fs(error, "rename"))?;
        plans.push(RenamePlan {
            from,
            to,
            from_raw: from_raw.to_string(),
            to_raw: to_raw.to_string(),
            kind: kind_of(&meta),
        });
    }
    let mut results = Vec::with_capacity(plans.len());
    let mut checks = Vec::with_capacity(plans.len());
    for (index, plan) in plans.iter().enumerate() {
        fs::rename(&plan.from.path, &plan.to).map_err(|error| map_rename_io(error, index))?;
        let from_removed = matches!(
            fs::symlink_metadata(&plan.from.path),
            Err(error) if error.kind() == io::ErrorKind::NotFound
        );
        let destination_kind = fs::symlink_metadata(&plan.to)
            .ok()
            .map(|meta| kind_of(&meta));
        let kind_match = destination_kind == Some(plan.kind);
        if !from_removed || !kind_match {
            return Err(readback_failed(format!(
                "rename readback failed for entry {index}"
            )));
        }
        results.push(json!({
            "from": plan.from_raw,
            "to": plan.to_raw,
            "from_resolved": plan.from.path.to_string_lossy(),
            "to_resolved": plan.to.to_string_lossy(),
            "kind": plan.kind.name(),
        }));
        checks.push(json!({
            "from_removed": from_removed,
            "to_exists": kind_match,
            "kind": plan.kind.name(),
        }));
    }
    let count = results.len();
    let mut value = result_value(
        ACTION_ID,
        "files",
        "rename",
        format!("renamed {count} item(s)"),
        json!({
            "renamed": count,
            "verified": true,
            "checks": checks,
        }),
    );
    value["renames"] = Value::Array(results);
    value["count"] = json!(count);
    Ok(value)
}

fn rename_entry(item: &Value, index: usize) -> Result<&Map<String, Value>, ToolError> {
    let object = item
        .as_object()
        .ok_or_else(|| invalid(format!("input.renames[{index}]: expected an object")))?;
    if let Some(key) = object
        .keys()
        .find(|key| !matches!(key.as_str(), "from" | "to"))
    {
        return Err(invalid(format!(
            "input.renames[{index}].{key}: unknown field"
        )));
    }
    Ok(object)
}

fn entry_path<'a>(
    object: &'a Map<String, Value>,
    index: usize,
    key: &str,
) -> Result<&'a str, ToolError> {
    let text = object
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| invalid(format!("input.renames[{index}].{key}: expected a string")))?;
    if text.trim().is_empty() {
        return Err(invalid(format!(
            "input.renames[{index}].{key}: must not be empty"
        )));
    }
    Ok(text)
}

fn map_rename_io(error: io::Error, index: usize) -> ToolError {
    match error.kind() {
        io::ErrorKind::NotFound => not_found(format!("rename[{index}]: path not found")),
        io::ErrorKind::PermissionDenied => {
            permission_denied(format!("rename[{index}]: permission denied"))
        }
        _ => backend_error(format!("rename[{index}] failed: {error}")),
    }
}
