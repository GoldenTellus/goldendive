//! `core.appearance`: set/toggle dark mode and verify via appearance readback.
use serde_json::{json, Value};

use super::args::{check_keys, require_object, required_str};
use super::error::{ensure_success, invalid, readback_failed};
use super::{result_value, CoreToolsExecutor};
use crate::registry::ToolError;

const ACTION_ID: &str = "core.appearance";
const QUERY_SCRIPT: &str =
    r#"tell application "System Events" to tell appearance preferences to get dark mode"#;
const SET_SCRIPT: &str = r#"on run argv
  set target to (item 1 of argv is "true")
  tell application "System Events"
    tell appearance preferences to set dark mode to target
    tell appearance preferences to get dark mode
  end tell
end run"#;

pub(crate) fn execute(exec: &CoreToolsExecutor, input: &Value) -> Result<Value, ToolError> {
    let input = require_object(input)?;
    check_keys(input, &["mode"])?;
    let requested = required_str(input, "mode", 16)?;
    if !matches!(requested, "dark" | "light" | "toggle") {
        return Err(invalid("input.mode: expected dark, light or toggle"));
    }
    let previous = query_dark(exec)?;
    let target = match requested {
        "dark" => true,
        "light" => false,
        _ => !previous,
    };
    if target != previous {
        let output = exec.run_osascript(SET_SCRIPT, &[target.to_string()])?;
        ensure_success(&output, "core.appearance set")?;
    }
    let confirmed = query_dark(exec)?;
    if confirmed != target {
        return Err(readback_failed(format!(
            "appearance readback is {}, expected {}",
            mode_name(confirmed),
            mode_name(target)
        )));
    }
    let mut value = result_value(
        ACTION_ID,
        "system_appearance",
        "mode",
        format!(
            "appearance set to {} (readback confirmed)",
            mode_name(confirmed)
        ),
        json!({
            "dark": confirmed,
            "mode": mode_name(confirmed),
            "verified": true,
        }),
    );
    value["mode"] = json!(mode_name(confirmed));
    value["requested"] = json!(requested);
    value["previous"] = json!(mode_name(previous));
    Ok(value)
}

fn query_dark(exec: &CoreToolsExecutor) -> Result<bool, ToolError> {
    let output = exec.run_osascript(QUERY_SCRIPT, &[])?;
    let stdout = ensure_success(&output, "core.appearance query")?;
    match stdout.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        _ => Err(readback_failed(
            "appearance query returned an unexpected value",
        )),
    }
}

fn mode_name(dark: bool) -> &'static str {
    if dark {
        "dark"
    } else {
        "light"
    }
}
