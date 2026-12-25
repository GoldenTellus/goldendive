//! `goldendive stop`: stop the active control-plane task.
#![forbid(unsafe_code)]

use std::time::Duration;

use serde_json::json;

use crate::args::{self, split_flag};
use crate::http_client;
use crate::CliError;

pub fn help() -> String {
    [
        "usage: goldendive stop [--task-id ID] [--url URL] [--token TOKEN] [--token-env VAR]",
        "       [--timeout-ms N] [--json]",
        "stop the active task on the loopback control plane (POST /agent/task/stop)",
        "  --task-id ID     require the active task to match ID (optional; positional accepted)",
        "  --url URL        loopback control-plane origin (default http://127.0.0.1:18790)",
        "  --token TOKEN    bearer token (default: GOLDENDIVE_MCP_TOKEN env)",
        "  --token-env VAR  read bearer token from VAR",
        "  --timeout-ms N   HTTP request timeout (default 5000)",
        "  --json           print the control-plane JSON response",
        "Stopping with no active task is reported as stopped=false (idempotent); tokens never print",
    ]
    .join("\n")
}

pub fn run(args: &[String]) -> Result<String, CliError> {
    let mut task_id: Option<String> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut url = http_client::DEFAULT_URL.to_string();
    let mut token: Option<String> = None;
    let mut token_env: Option<String> = None;
    let mut timeout_ms = 5_000u64;
    let mut json_out = false;
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if let Some((flag, inline)) = split_flag(arg) {
            match flag {
                "--task-id" => {
                    task_id = Some(args::option_value(args, &mut i, inline, "--task-id")?)
                }
                "--url" => url = args::option_value(args, &mut i, inline, "--url")?,
                "--token" => token = Some(args::option_value(args, &mut i, inline, "--token")?),
                "--token-env" => {
                    token_env = Some(args::option_value(args, &mut i, inline, "--token-env")?);
                }
                "--timeout-ms" => {
                    let value = args::option_value(args, &mut i, inline, "--timeout-ms")?;
                    timeout_ms = args::parse_u64(&value, "--timeout-ms")?;
                    if timeout_ms == 0 {
                        return Err(CliError::InvalidArgs(
                            "--timeout-ms must be positive".into(),
                        ));
                    }
                }
                "--json" => {
                    if inline.is_some() {
                        return Err(CliError::InvalidArgs("--json takes no value".into()));
                    }
                    json_out = true;
                }
                other => return Err(CliError::InvalidArgs(format!("unknown flag {other}"))),
            }
        } else {
            positional.push(arg.clone());
        }
        i += 1;
    }
    if positional.len() > 1 {
        return Err(CliError::InvalidArgs(format!(
            "unexpected arguments: {}",
            positional.join(" ")
        )));
    }
    if let Some(positional_id) = positional.pop() {
        if task_id.is_some() {
            return Err(CliError::InvalidArgs(
                "pass the task id positionally or via --task-id, not both".into(),
            ));
        }
        task_id = Some(positional_id);
    }
    if let Some(id) = &task_id {
        if id.trim().is_empty() || id.chars().any(char::is_control) || id.chars().count() > 256 {
            return Err(CliError::InvalidArgs(
                "task id must be a non-empty string (<=256 chars)".into(),
            ));
        }
    }
    let body = match &task_id {
        Some(id) => json!({"task_id": id.trim()}),
        None => json!({}),
    };
    let client_token = http_client::resolve_client_token(token.as_deref(), token_env.as_deref())?;
    let response = http_client::post_json(
        &url,
        gd_mcp::AGENT_TASK_STOP_PATH,
        client_token.as_deref(),
        &body,
        Duration::from_millis(timeout_ms),
    )?;
    if json_out {
        return Ok(response.to_string());
    }
    let stopped = response
        .get("stopped")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let status = response
        .get("status")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("unknown");
    let returned_id = response
        .get("task_id")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("-");
    if stopped {
        Ok(format!(
            "stop: stopped task_id={returned_id} status={status}"
        ))
    } else {
        Ok(format!("stop: no active task (status={status})"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_args_before_network() {
        assert!(matches!(
            run(&["--bogus".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["a".into(), "b".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["a".into(), "--task-id".into(), "b".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&[
                "--url".into(),
                "http://127.0.0.1:1".into(),
                "--timeout-ms".into(),
                "100".into()
            ]),
            Err(CliError::Unavailable(_)) | Err(CliError::Io(_))
        ));
    }
}
