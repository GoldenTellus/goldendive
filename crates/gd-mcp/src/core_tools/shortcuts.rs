//! `core.shortcuts`: create/list/run via static `shortcuts` CLI argv.
use std::fs;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Map, Value};

use super::args::{action_arg, check_keys, optional_text, require_object, required_str};
use super::error::{
    backend_error, ensure_success, invalid, not_found, permission_denied, readback_failed,
};
use super::shortcut_plist::{build_unsigned_xml, ShortcutAction};
use super::{result_value, CoreToolsExecutor};
use crate::registry::ToolError;

const ACTION_ID: &str = "core.shortcuts";
const MAX_ACTIONS: usize = 20;
const MAX_LISTED: usize = 500;
const ACTION_TYPES: [&str; 6] = [
    "show_result",
    "show_alert",
    "show_notification",
    "speak_text",
    "open_url",
    "text",
];
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub(crate) fn execute(exec: &CoreToolsExecutor, input: &Value) -> Result<Value, ToolError> {
    let input = require_object(input)?;
    let action = action_arg(input, &["create", "list", "run"], None)?;
    match action {
        "list" => list(exec, input),
        "run" => run(exec, input),
        "create" => create(exec, input),
        _ => unreachable!("action_arg restricts values"),
    }
}

fn list(exec: &CoreToolsExecutor, input: &Map<String, Value>) -> Result<Value, ToolError> {
    check_keys(input, &["action"])?;
    let (names, truncated) = list_names(exec)?;
    let count = names.len();
    let mut value = result_value(
        ACTION_ID,
        "shortcuts",
        "list",
        format!("listed {count} shortcut(s)"),
        json!({"listed": count, "truncated": truncated, "verified": true}),
    );
    value["shortcuts"] = json!(names);
    value["count"] = json!(count);
    value["truncated"] = json!(truncated);
    Ok(value)
}

fn run(exec: &CoreToolsExecutor, input: &Map<String, Value>) -> Result<Value, ToolError> {
    check_keys(input, &["action", "name"])?;
    let name = required_str(input, "name", 120)?;
    let (names, _) = list_names(exec)?;
    if !names.iter().any(|item| item == name) {
        return Err(not_found(format!("shortcut not found: {name}")));
    }
    let output = exec.run_shortcuts(
        &["run".to_string(), name.to_string()],
        CoreToolsExecutor::long_timeout_ms(),
    )?;
    ensure_success(&output, "core.shortcuts run")?;
    let mut value = result_value(
        ACTION_ID,
        "shortcuts",
        "run",
        format!("ran shortcut {name} (list readback confirmed)"),
        json!({"listed": true, "name": name, "verified": true}),
    );
    value["name"] = json!(name);
    Ok(value)
}

fn create(exec: &CoreToolsExecutor, input: &Map<String, Value>) -> Result<Value, ToolError> {
    check_keys(input, &["action", "name", "actions"])?;
    let name = required_str(input, "name", 100)?;
    if name.contains(['/', '\\', ':']) || matches!(name, "." | "..") {
        return Err(invalid("input.name: path separators are not allowed"));
    }
    let actions = parse_actions(input)?;
    let destination_raw = format!("~/Desktop/{name}.shortcut");
    let destination = exec.paths().resolve_destination(&destination_raw, None)?;
    match fs::symlink_metadata(&destination) {
        Ok(_) => return Err(invalid("input.name: shortcut file already exists")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(map_fs(error, "create")),
    }
    let unsigned_xml = build_unsigned_xml(name, &actions);
    let temp = temp_path();
    if let Err(error) = fs::write(&temp, unsigned_xml.as_bytes()) {
        return Err(map_fs(error, "create"));
    }
    #[cfg(unix)]
    set_private_file(&temp);
    let sign_args = vec![
        "sign".to_string(),
        "--mode".to_string(),
        "anyone".to_string(),
        "--input".to_string(),
        temp.to_string_lossy().into_owned(),
        "--output".to_string(),
        destination.to_string_lossy().into_owned(),
    ];
    let result = exec
        .run_shortcuts(&sign_args, CoreToolsExecutor::long_timeout_ms())
        .and_then(|output| ensure_success(&output, "core.shortcuts sign").map(|_| ()));
    let _ = fs::remove_file(&temp);
    if let Err(error) = result {
        let _ = fs::remove_file(&destination);
        return Err(error);
    }
    let meta = match fs::symlink_metadata(&destination) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(readback_failed(
                "shortcuts create readback found no signed shortcut file",
            ));
        }
        Err(error) => return Err(map_fs(error, "create readback")),
    };
    if !meta.is_file() || meta.len() == 0 {
        return Err(readback_failed(
            "shortcuts create readback found no signed shortcut file",
        ));
    }
    let types: Vec<Value> = actions.iter().map(|action| json!(action.kind)).collect();
    let mut value = result_value(
        ACTION_ID,
        "shortcuts",
        "create",
        format!(
            "created signed shortcut file for {name} ({})",
            actions.len()
        ),
        json!({
            "signed_file": true,
            "size_bytes": meta.len(),
            "verified": true,
        }),
    );
    value["name"] = json!(name);
    value["path"] = json!(destination.to_string_lossy());
    value["signed_file"] = json!(true);
    value["size_bytes"] = json!(meta.len());
    value["actions"] = Value::Array(types);
    value["limitation"] =
        json!("shortcuts(1) cannot import programmatically; open the signed file to install it");
    Ok(value)
}

fn list_names(exec: &CoreToolsExecutor) -> Result<(Vec<String>, bool), ToolError> {
    let output = exec.run_shortcuts(
        &["list".to_string()],
        CoreToolsExecutor::default_timeout_ms(),
    )?;
    let stdout = ensure_success(&output, "core.shortcuts list")?;
    let mut names = Vec::new();
    let mut truncated = false;
    for line in stdout.lines() {
        let name = line.trim();
        if name.is_empty() {
            continue;
        }
        if names.len() >= MAX_LISTED {
            truncated = true;
            break;
        }
        names.push(name.to_string());
    }
    Ok((names, truncated))
}

fn parse_actions(input: &Map<String, Value>) -> Result<Vec<ShortcutAction>, ToolError> {
    let value = input
        .get("actions")
        .ok_or_else(|| invalid("input.actions: required"))?;
    let items = value
        .as_array()
        .filter(|items| !items.is_empty())
        .ok_or_else(|| invalid("input.actions: expected a non-empty array"))?;
    if items.len() > MAX_ACTIONS {
        return Err(invalid(format!(
            "input.actions: at most {MAX_ACTIONS} actions are allowed"
        )));
    }
    let mut actions = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let object = item
            .as_object()
            .ok_or_else(|| invalid(format!("input.actions[{index}]: expected an object")))?;
        check_keys(object, &["type", "text", "url", "title", "message", "body"])
            .map_err(|_| invalid(format!("input.actions[{index}]: unknown field")))?;
        let kind = required_str(object, "type", 32)?;
        if !ACTION_TYPES.contains(&kind) {
            return Err(invalid(format!(
                "input.actions[{index}].type: unsupported action type"
            )));
        }
        let text = optional_text(object, "text", 1000)?.map(str::to_string);
        let url = optional_text(object, "url", 2048)?.map(str::to_string);
        let title = optional_text(object, "title", 1000)?.map(str::to_string);
        let message = optional_text(object, "message", 1000)?.map(str::to_string);
        let body = optional_text(object, "body", 1000)?.map(str::to_string);
        match kind {
            "show_result" | "speak_text" | "text" if text.is_none() => {
                return Err(invalid(format!(
                    "input.actions[{index}].text: required for {kind}"
                )));
            }
            "open_url" if url.is_none() => {
                return Err(invalid(format!(
                    "input.actions[{index}].url: required for open_url"
                )));
            }
            _ => {}
        }
        actions.push(ShortcutAction {
            kind: kind.to_string(),
            text,
            url,
            title,
            message,
            body,
        });
    }
    Ok(actions)
}

fn temp_path() -> std::path::PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "gd-core-shortcut-{}-{seq}.shortcut",
        std::process::id()
    ))
}

#[cfg(unix)]
fn set_private_file(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

fn map_fs(error: io::Error, context: &str) -> ToolError {
    match error.kind() {
        io::ErrorKind::NotFound => not_found(format!("{context}: path not found")),
        io::ErrorKind::PermissionDenied => {
            permission_denied(format!("{context}: permission denied"))
        }
        _ => backend_error(format!("{context}: {error}")),
    }
}
