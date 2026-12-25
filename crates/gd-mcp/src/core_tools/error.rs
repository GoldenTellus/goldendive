//! Structured tool errors and external-command result checks for core tools.
use serde_json::Value;

use super::runner::{CommandOutput, RunnerError};
use crate::registry::ToolError;

pub fn invalid(message: impl Into<String>) -> ToolError {
    ToolError::new("invalid_args", message)
}

pub fn forbidden(message: impl Into<String>) -> ToolError {
    ToolError::new("forbidden_path", message)
}

pub fn not_found(message: impl Into<String>) -> ToolError {
    ToolError::new("not_found", message)
}

pub fn readback_failed(message: impl Into<String>) -> ToolError {
    ToolError::new("readback_failed", message)
}

pub fn permission_denied(message: impl Into<String>) -> ToolError {
    ToolError::new("permission_denied", message)
}

pub fn backend_unavailable(message: impl Into<String>) -> ToolError {
    ToolError::new("backend_unavailable", message)
}

pub fn backend_error(message: impl Into<String>) -> ToolError {
    ToolError::new("backend_error", message)
}

pub fn sanitize(text: &str, limit: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(limit)
        .collect()
}

pub fn map_runner_error(error: RunnerError, what: &str) -> ToolError {
    match error {
        RunnerError::Spawn(detail) => {
            backend_unavailable(format!("{what}: {}", sanitize(&detail, 160)))
        }
        RunnerError::Timeout => ToolError::new("timeout", format!("{what} timed out")),
        RunnerError::OutputLimit => {
            ToolError::new("output_too_large", format!("{what} output exceeded limit"))
        }
        RunnerError::Io(detail) => backend_error(format!("{what}: {}", sanitize(&detail, 160))),
    }
}

/// Require exit status 0 and return stdout.
pub fn ensure_success(output: &CommandOutput, what: &str) -> Result<String, ToolError> {
    if output.status == 0 {
        return Ok(output.stdout.clone());
    }
    let detail = if output.stderr.trim().is_empty() {
        output.stdout.as_str()
    } else {
        output.stderr.as_str()
    };
    let lower = detail.to_ascii_lowercase();
    let denied = [
        "not authorized",
        "not allowed",
        "assistive",
        "-1743",
        "erraeeventnotpermitted",
        "permission",
        "operation not permitted",
    ]
    .iter()
    .any(|needle| lower.contains(needle));
    if denied {
        return Err(permission_denied(format!(
            "{what}: {}",
            sanitize(detail, 200)
        )));
    }
    Err(backend_error(format!(
        "{what} failed (exit {}): {}",
        output.status,
        sanitize(detail, 200)
    )))
}

/// Parse stdout as a script JSON object, mapping script-level `{ok:false,error}`.
pub fn parse_json_output(output: &CommandOutput, what: &str) -> Result<Value, ToolError> {
    let stdout = ensure_success(output, what)?;
    parse_script_json(&stdout, what)
}

pub fn parse_script_json(text: &str, what: &str) -> Result<Value, ToolError> {
    let value: Value = serde_json::from_str(text.trim())
        .map_err(|_| readback_failed(format!("{what}: backend returned malformed JSON")))?;
    if value.get("ok").and_then(Value::as_bool) == Some(false) {
        let code = value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("error");
        return Err(script_error(code, what));
    }
    Ok(value)
}

fn script_error(code: &str, what: &str) -> ToolError {
    match code {
        "no_document" | "not_found" | "no_chart" | "missing" => {
            not_found(format!("{what}: {}", code.replace('_', " ")))
        }
        "permission" | "not_allowed" | "permission_denied" => {
            permission_denied(format!("{what}: permission denied"))
        }
        "readback_failed" | "open_failed" => readback_failed(format!("{what}: {code}")),
        "unsupported" => ToolError::new("unsupported", format!("{what}: unsupported by backend")),
        other => backend_error(format!("{what}: backend error: {}", sanitize(other, 80))),
    }
}
