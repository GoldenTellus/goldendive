//! `goldendive run`: submit an `/agent/task` instruction to a loopback control plane.
#![forbid(unsafe_code)]

use std::time::Duration;

use serde_json::{json, Map, Value};

use crate::args::{self, split_flag};
use crate::http_client;
use crate::CliError;

pub fn help() -> String {
    [
        "usage: goldendive run <instruction> [--app APP]... [options]",
        "submit an external task to the loopback A-05 control plane (POST /agent/task)",
        "  --app APP                whitelisted app target (repeatable; 1-8 required)",
        "  --instruction TEXT       instruction alternative to the positional argument",
        "  --max-turns N            planner turn cap 1-40 (default 20 on the server)",
        "  --max-seconds N          task time budget 10-900 (default 300 on the server)",
        "  --approve acts|none      approval policy (default acts)",
        "  --approval-seconds N     approval timeout 5-900 (default 300)",
        "  --url URL                loopback control-plane origin (default http://127.0.0.1:18790)",
        "  --token TOKEN            bearer token (default: GOLDENDIVE_MCP_TOKEN env)",
        "  --token-env VAR          read bearer token from VAR",
        "  --timeout-ms N           HTTP request timeout (default derived from --max-seconds)",
        "  --json                   print the control-plane JSON response",
        "The server executes the task; the CLI itself never injects OS input or prints tokens",
    ]
    .join("\n")
}

pub fn run(args: &[String]) -> Result<String, CliError> {
    let mut instruction_flag: Option<String> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut apps: Vec<String> = Vec::new();
    let mut max_turns: Option<u64> = None;
    let mut max_seconds: Option<u64> = None;
    let mut approve: Option<String> = None;
    let mut approval_seconds: Option<u64> = None;
    let mut url = http_client::DEFAULT_URL.to_string();
    let mut token: Option<String> = None;
    let mut token_env: Option<String> = None;
    let mut timeout_ms: Option<u64> = None;
    let mut json_out = false;
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if let Some((flag, inline)) = split_flag(arg) {
            match flag {
                "--app" => apps.push(args::option_value(args, &mut i, inline, "--app")?),
                "--instruction" | "--text" => {
                    if instruction_flag.is_some() {
                        return Err(CliError::InvalidArgs(
                            "provide the instruction only once".into(),
                        ));
                    }
                    instruction_flag = Some(args::option_value(args, &mut i, inline, flag)?);
                }
                "--max-turns" => {
                    let value = args::option_value(args, &mut i, inline, "--max-turns")?;
                    let n = args::parse_u64(&value, "--max-turns")?;
                    if !(1..=40).contains(&n) {
                        return Err(CliError::InvalidArgs(
                            "--max-turns must be between 1 and 40".into(),
                        ));
                    }
                    max_turns = Some(n);
                }
                "--max-seconds" => {
                    let value = args::option_value(args, &mut i, inline, "--max-seconds")?;
                    let n = args::parse_u64(&value, "--max-seconds")?;
                    if !(10..=900).contains(&n) {
                        return Err(CliError::InvalidArgs(
                            "--max-seconds must be between 10 and 900".into(),
                        ));
                    }
                    max_seconds = Some(n);
                }
                "--approve" => {
                    let value = args::option_value(args, &mut i, inline, "--approve")?;
                    if !matches!(value.as_str(), "acts" | "none") {
                        return Err(CliError::InvalidArgs(
                            "--approve must be 'acts' or 'none'".into(),
                        ));
                    }
                    approve = Some(value);
                }
                "--approval-seconds" => {
                    let value = args::option_value(args, &mut i, inline, "--approval-seconds")?;
                    let n = args::parse_u64(&value, "--approval-seconds")?;
                    if !(5..=900).contains(&n) {
                        return Err(CliError::InvalidArgs(
                            "--approval-seconds must be between 5 and 900".into(),
                        ));
                    }
                    approval_seconds = Some(n);
                }
                "--url" => url = args::option_value(args, &mut i, inline, "--url")?,
                "--token" => token = Some(args::option_value(args, &mut i, inline, "--token")?),
                "--token-env" => {
                    token_env = Some(args::option_value(args, &mut i, inline, "--token-env")?);
                }
                "--timeout-ms" => {
                    let value = args::option_value(args, &mut i, inline, "--timeout-ms")?;
                    let n = args::parse_u64(&value, "--timeout-ms")?;
                    if n == 0 {
                        return Err(CliError::InvalidArgs(
                            "--timeout-ms must be positive".into(),
                        ));
                    }
                    timeout_ms = Some(n);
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
    let instruction = match (instruction_flag, positional.is_empty()) {
        (Some(text), true) => text,
        (None, false) => positional.join(" "),
        (Some(_), false) => {
            return Err(CliError::InvalidArgs(
                "pass the instruction positionally or via --instruction, not both".into(),
            ))
        }
        (None, true) => {
            return Err(CliError::InvalidArgs(
                "run requires an instruction: goldendive run <instruction> --app APP".into(),
            ))
        }
    };
    let instruction = instruction.trim();
    if instruction.is_empty() {
        return Err(CliError::InvalidArgs(
            "instruction must not be empty".into(),
        ));
    }
    if instruction.chars().count() > 8192 {
        return Err(CliError::InvalidArgs(
            "instruction must be at most 8192 characters".into(),
        ));
    }
    if apps.is_empty() {
        return Err(CliError::InvalidArgs(
            "run requires at least one --app APP".into(),
        ));
    }
    if apps.len() > 8 {
        return Err(CliError::InvalidArgs(
            "run accepts at most 8 --app values".into(),
        ));
    }
    for app in &apps {
        if app.trim().is_empty() || app.chars().any(char::is_control) {
            return Err(CliError::InvalidArgs(
                "--app must be a non-empty app name without control characters".into(),
            ));
        }
    }
    let mut body = Map::new();
    body.insert("instruction".into(), Value::String(instruction.to_string()));
    body.insert(
        "apps".into(),
        Value::Array(
            apps.iter()
                .map(|app| Value::String(app.trim().to_string()))
                .collect(),
        ),
    );
    if let Some(n) = max_turns {
        body.insert("max_turns".into(), json!(n));
    }
    if let Some(n) = max_seconds {
        body.insert("max_seconds".into(), json!(n));
    }
    if let Some(value) = approve {
        body.insert("approve".into(), Value::String(value));
    }
    if let Some(n) = approval_seconds {
        body.insert("approval_seconds".into(), json!(n));
    }
    let timeout = match timeout_ms {
        Some(ms) => Duration::from_millis(ms),
        None => Duration::from_millis(max_seconds.unwrap_or(300).saturating_add(10) * 1000),
    };
    let client_token = http_client::resolve_client_token(token.as_deref(), token_env.as_deref())?;
    let response = http_client::post_json(
        &url,
        gd_mcp::AGENT_TASK_PATH,
        client_token.as_deref(),
        &Value::Object(body),
        timeout,
    )?;
    if json_out {
        return Ok(response.to_string());
    }
    Ok(format_task_response(&response))
}

fn format_task_response(response: &Value) -> String {
    let task_id = response
        .get("task_id")
        .and_then(Value::as_str)
        .unwrap_or("-");
    let status = response
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let steps = response
        .get("steps_total")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let effect = response
        .pointer("/result/effect")
        .and_then(Value::as_str)
        .or_else(|| {
            response
                .pointer("/result/result/effect")
                .and_then(Value::as_str)
        });
    let mut line = format!("run: task_id={task_id} status={status} steps={steps}");
    if let Some(effect) = effect {
        line.push_str(&format!(" effect={effect}"));
    }
    if let Some(approval_id) = response
        .pointer("/pending/approval_id")
        .and_then(Value::as_str)
    {
        line.push_str(&format!(" pending_approval={approval_id}"));
    }
    if let Some(error) = response.get("error") {
        let code = error
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("task_error");
        let message = error.get("message").and_then(Value::as_str).unwrap_or("");
        line.push_str(&format!(" error={code}: {message}"));
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_instruction_apps_and_ranges_before_network() {
        // Invalid args are rejected before any socket connect attempt.
        assert!(matches!(
            run(&[
                "click 1 2".into(),
                "--app".into(),
                "Safari".into(),
                "--max-turns".into(),
                "0".into()
            ]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["--app".into(), "Safari".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["click 1 2".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&[
                "click 1 2".into(),
                "--app".into(),
                "Safari".into(),
                "--approve".into(),
                "all".into()
            ]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&[
                "x".into(),
                "--app".into(),
                "Safari".into(),
                "--url".into(),
                "https://evil.example".into(),
            ]),
            Err(CliError::InvalidArgs(_))
        ));
        let apps: Vec<String> = (0..9)
            .flat_map(|i| vec!["--app".to_string(), format!("A{i}")])
            .collect();
        let mut args = vec!["x".into()];
        args.extend(apps);
        assert!(matches!(run(&args), Err(CliError::InvalidArgs(_))));
        let mut args = vec!["x".into()];
        args.extend((0..9).flat_map(|i| vec!["--app".to_string(), format!("A{i}")]));
        assert!(matches!(run(&args), Err(CliError::InvalidArgs(_))));
        assert!(matches!(
            run(&[
                "x".into(),
                "--app".into(),
                "Safari".into(),
                "--instruction".into(),
                "y".into(),
            ]),
            Err(CliError::InvalidArgs(_))
        ));
    }

    #[test]
    fn unreachable_control_plane_maps_to_unavailable() {
        let err = run(&[
            "click 1 2".into(),
            "--app".into(),
            "Safari".into(),
            "--url".into(),
            "http://127.0.0.1:1".into(),
            "--timeout-ms".into(),
            "200".into(),
        ])
        .unwrap_err();
        assert_eq!(err.exit_code(), 3, "{err}");
    }

    #[test]
    fn formats_task_response_fields() {
        let out = format_task_response(&json!({
            "task_id": "task-1",
            "status": "done",
            "steps_total": 1,
            "result": {"effect": "unverifiable"},
        }));
        assert!(out.contains("task_id=task-1 status=done steps=1 effect=unverifiable"));
        let pending = format_task_response(&json!({
            "task_id": "task-2",
            "status": "running",
            "steps_total": 0,
            "pending": {"approval_id": "appr-1"},
        }));
        assert!(pending.contains("pending_approval=appr-1"));
        let error = format_task_response(&json!({
            "task_id": "task-3",
            "status": "error",
            "error": {"code": "refused", "message": "blocked"},
        }));
        assert!(error.contains("error=refused: blocked"));
    }
}
