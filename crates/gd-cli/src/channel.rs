//! `goldendive channel claude|antigravity`: attach this CLI to the loopback
//! channel hub (`POST /channel/attach`) with versioned JSON.
#![forbid(unsafe_code)]

use std::time::Duration;

use gd_mcp::channel::{
    ChannelType, CHANNEL_ATTACH_PATH, CHANNEL_PROTOCOL, MAX_BRIDGE_CHARS, MAX_CLIENT_CHARS,
    MAX_MODEL_CHARS,
};
use serde_json::{json, Map, Value};

use crate::args::{self, split_flag};
use crate::http_client;
use crate::CliError;

pub fn help() -> String {
    [
        "usage: goldendive channel <claude|antigravity> [options]",
        "attach a built-in channel/decider session to the loopback control plane",
        "  --url URL             loopback control-plane base URL (default http://127.0.0.1:18790)",
        "  --token TOKEN         bearer token (never printed)",
        "  --token-env VAR       read the bearer token from VAR",
        "  --bridge-id ID        stable bridge id for this session (default: server generated)",
        "  --model NAME          optional model label recorded on the channel",
        "  --timeout-ms N        HTTP timeout in milliseconds (default 5000)",
        "  --json                print the attach response (including channel handle) as JSON",
        "channels: claude (claude-code) and antigravity only; OpenCode/Codex and other",
        "clients are external MCP clients, not channels. Live Claude Code/Antigravity CLI",
        "processes are not started by this command; it attaches to the local hub only.",
    ]
    .join("\n")
}

struct ChannelOptions {
    url: String,
    token: Option<String>,
    token_env: Option<String>,
    bridge_id: Option<String>,
    model: Option<String>,
    timeout_ms: u64,
    json: bool,
}

impl Default for ChannelOptions {
    fn default() -> Self {
        Self {
            url: http_client::DEFAULT_URL.to_string(),
            token: None,
            token_env: None,
            bridge_id: None,
            model: None,
            timeout_ms: http_client::DEFAULT_TIMEOUT.as_millis() as u64,
            json: false,
        }
    }
}

pub fn run(args: &[String]) -> Result<String, CliError> {
    if args.iter().any(|arg| args::is_help(arg)) {
        return Ok(help());
    }
    let Some(name) = args.first() else {
        return Err(CliError::InvalidArgs(
            "missing channel type: expected claude or antigravity".into(),
        ));
    };
    let channel_type = match name.as_str() {
        "claude" => ChannelType::ClaudeCode,
        "antigravity" => ChannelType::Antigravity,
        other => {
            let safe: String = other.chars().filter(|c| !c.is_control()).take(32).collect();
            return Err(CliError::InvalidArgs(format!(
                "unknown channel '{safe}' (expected claude or antigravity)"
            )));
        }
    };
    let options = parse_options(&args[1..])?;
    attach(channel_type, &options)
}

fn parse_options(args: &[String]) -> Result<ChannelOptions, CliError> {
    let mut options = ChannelOptions::default();
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if let Some((flag, inline)) = split_flag(arg) {
            match flag {
                "--url" => {
                    options.url = args::option_value(args, &mut i, inline, "--url")?;
                }
                "--token" => {
                    options.token = Some(args::option_value(args, &mut i, inline, "--token")?);
                }
                "--token-env" => {
                    options.token_env =
                        Some(args::option_value(args, &mut i, inline, "--token-env")?);
                }
                "--bridge-id" => {
                    let value = args::option_value(args, &mut i, inline, "--bridge-id")?;
                    options.bridge_id =
                        Some(validated_label(&value, "--bridge-id", MAX_BRIDGE_CHARS)?);
                }
                "--model" => {
                    let value = args::option_value(args, &mut i, inline, "--model")?;
                    options.model = Some(validated_label(&value, "--model", MAX_MODEL_CHARS)?);
                }
                "--timeout-ms" => {
                    let value = args::option_value(args, &mut i, inline, "--timeout-ms")?;
                    let millis = args::parse_u64(&value, "--timeout-ms")?;
                    if millis == 0 {
                        return Err(CliError::InvalidArgs(
                            "--timeout-ms must be greater than 0".into(),
                        ));
                    }
                    options.timeout_ms = millis;
                }
                "--json" => {
                    if inline.is_some() {
                        return Err(CliError::InvalidArgs("--json takes no value".into()));
                    }
                    options.json = true;
                }
                other => return Err(CliError::InvalidArgs(format!("unknown flag {other}"))),
            }
        } else {
            return Err(CliError::InvalidArgs(format!("unexpected argument {arg}")));
        }
        i += 1;
    }
    Ok(options)
}

fn validated_label(value: &str, flag: &str, max: usize) -> Result<String, CliError> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) || trimmed.chars().count() > max
    {
        return Err(CliError::InvalidArgs(format!(
            "{flag} must be at most {max} printable characters"
        )));
    }
    Ok(trimmed.to_string())
}

fn attach(channel_type: ChannelType, options: &ChannelOptions) -> Result<String, CliError> {
    let token =
        http_client::resolve_client_token(options.token.as_deref(), options.token_env.as_deref())?;
    let client = format!("goldendive-cli/{}", env!("CARGO_PKG_VERSION"));
    let client: String = client.chars().take(MAX_CLIENT_CHARS).collect();
    let mut body = Map::new();
    body.insert("version".into(), json!(CHANNEL_PROTOCOL));
    body.insert("type".into(), json!(channel_type.as_str()));
    body.insert("client".into(), json!(client));
    if let Some(bridge_id) = &options.bridge_id {
        body.insert("bridge_id".into(), json!(bridge_id));
    }
    if let Some(model) = &options.model {
        body.insert("model".into(), json!(model));
    }
    let value = http_client::post_json(
        &options.url,
        CHANNEL_ATTACH_PATH,
        token.as_deref(),
        &Value::Object(body),
        Duration::from_millis(options.timeout_ms),
    )?;
    if options.json {
        return Ok(value.to_string());
    }
    let channel_id = value
        .get("channel_id")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let state = value
        .pointer("/channel/state")
        .and_then(Value::as_str)
        .unwrap_or("attached");
    let backend = value
        .get("backend")
        .and_then(Value::as_str)
        .unwrap_or("queue");
    let protocol = value
        .get("protocol")
        .and_then(Value::as_str)
        .unwrap_or(CHANNEL_PROTOCOL);
    Ok(format!(
        "attached channel {channel_id} ({}) state={state} backend={backend} protocol={protocol}",
        channel_type.as_str()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn help_and_parse_errors_are_stable() {
        let help = run(&owned(&["--help"])).unwrap();
        assert!(help.contains("usage: goldendive channel <claude|antigravity>"));
        assert!(help.contains("OpenCode/Codex"));
        assert!(run(&owned(&["claude", "--help"]))
            .unwrap()
            .contains("claude|antigravity"));
        assert_eq!(run(&owned(&[])).unwrap_err().exit_code(), 2);
        assert_eq!(run(&owned(&["opencode"])).unwrap_err().exit_code(), 2);
        assert_eq!(
            run(&owned(&["claude", "--bogus"])).unwrap_err().exit_code(),
            2
        );
        assert_eq!(
            run(&owned(&["claude", "--timeout-ms", "0"]))
                .unwrap_err()
                .exit_code(),
            2
        );
        assert_eq!(
            run(&owned(&["claude", "--bridge-id", " "]))
                .unwrap_err()
                .exit_code(),
            2
        );
        assert_eq!(
            run(&owned(&["claude", "--url", "https://evil.example"]))
                .unwrap_err()
                .exit_code(),
            2
        );
        assert_eq!(
            run(&owned(&["claude", "extra"])).unwrap_err().exit_code(),
            2
        );
    }
}
